//! One handoff for the map, GUI values and window placements. A
//! draft is invisible until the last world callback has returned. Native
//! resources are revocable, so a surviving reader cannot authorize a draw.
use super::{flags, icons, snapshot::WorldSnapshot, SceneInput};
use std::{
    marker::PhantomData,
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Default)]
pub(super) struct Draft {
    pub idler: usize,
    pub sequence: u64,
    pub world: Arc<WorldSnapshot>,
    pub flags: flags::Snapshot,
    pub input: SceneInput,
    pub icons: icons::Snapshot,
}

// A draw may consume main-thread bindings, including native window keys.
// Never send the lease to the simulation or background computation.
pub(in crate::drawing) struct Frame {
    pub(super) data: Arc<Draft>,
    _main: PhantomData<*const ()>,
}

impl Frame {
    #[cfg(feature = "dev")]
    pub(in crate::drawing) fn sequence(&self) -> u64 {
        self.data.sequence
    }

    pub(in crate::drawing) fn idler(&self) -> usize {
        self.data.idler
    }
}

#[derive(Default)]
struct State {
    generation: u64,
    draft: Option<Draft>,
    current: Option<Arc<Draft>>,
    // Alternate value storage so the previous mesh bindings can be live
    // while their replacements are being copied.
    spare: Option<Draft>,
    retry_inline: bool,
}

#[derive(Default)]
pub(super) struct Publication(Mutex<State>);

impl Publication {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn begin(&self, idler: usize) -> Option<Draft> {
        let mut state = self.state();
        if state.retry_inline {
            return None;
        }
        state.generation = state.generation.wrapping_add(1);
        state.draft = None;
        let mut next = state.spare.take().unwrap_or_default();
        if let Some(mut old) = state.current.take().and_then(Arc::into_inner) {
            old.icons = icons::Snapshot::default();
            old.input = SceneInput::default();
            state.spare = Some(old);
        }
        next.idler = idler;
        next.sequence = state.generation;
        if Arc::get_mut(&mut next.world).is_none() {
            next.world = Arc::default();
        }
        Some(next)
    }

    /// Optional work runs both while sealing and after publication.
    /// Never wait under a font page lock, including during a nested reset.
    pub fn generation_is(&self, sequence: u64) -> bool {
        self.0.try_lock().is_ok_and(|state| state.generation == sequence)
    }

    pub fn owns(&self, draft: &Draft) -> bool {
        self.current_generation(draft.sequence)
    }

    pub fn current_generation(&self, sequence: u64) -> bool {
        self.state().generation == sequence
    }

    pub fn stage(&self, draft: Draft) -> bool {
        let mut state = self.state();
        if state.generation != draft.sequence {
            return false;
        }
        state.draft = Some(draft);
        true
    }

    pub fn take(&self) -> Option<Draft> {
        self.state().draft.take()
    }

    pub fn commit(&self, draft: Draft) -> Option<Frame> {
        let mut state = self.state();
        if state.generation != draft.sequence {
            return None;
        }
        let data = Arc::new(draft);
        state.current = Some(data.clone());
        Some(Frame { data, _main: PhantomData })
    }

    pub fn active(&self) -> bool {
        self.state().current.is_some()
    }

    #[cfg(feature = "dev")]
    pub fn published_sequence(&self) -> Option<u64> {
        self.state().current.as_ref().map(|frame| frame.sequence)
    }

    pub fn current(&self) -> Option<Frame> {
        let data = self.state().current.clone()?;
        Some(Frame { data, _main: PhantomData })
    }

    pub fn acquire(&self, idler: usize, held: Option<usize>, must_draw_here: bool) -> Option<Frame> {
        if held.is_some() || must_draw_here {
            return None;
        }
        self.current().filter(|frame| frame.idler() == idler)
    }

    pub fn valid(&self, frame: &Frame) -> bool {
        self.state().current.as_ref().is_some_and(|current| Arc::ptr_eq(current, &frame.data))
    }

    // Never revoke a newer generation if a native call reentered the
    // scheduler. A failed seal cannot present inline at the old draw site.
    // Give the next native frame that opportunity to prevent starvation.
    pub fn retire(&self, sequence: u64, retry_inline: bool) -> bool {
        let mut state = self.state();
        if state.generation != sequence {
            return false;
        }
        *state = State { generation: state.generation.wrapping_add(1), retry_inline, ..State::default() };
        true
    }

    pub fn clear(&self) {
        let mut state = self.state();
        *state = State { generation: state.generation.wrapping_add(1), ..State::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_capture_and_borrowed_readers_cannot_cross_a_reset_or_reused_address() {
        let frames = Publication::default();
        let old = frames.begin(6).unwrap();
        assert!(frames.generation_is(old.sequence));
        frames.clear();
        assert!(!frames.generation_is(old.sequence));
        assert!(!frames.stage(old));
        assert!(frames.stage(frames.begin(6).unwrap()));
        assert!(frames.current().is_none());
        let draft = frames.take().unwrap();
        frames.clear();
        assert!(frames.commit(draft).is_none());
        let first = frames.commit(frames.begin(6).unwrap()).unwrap();
        assert!(frames.generation_is(first.data.sequence));
        let again = frames.acquire(6, None, false).unwrap();
        assert!(Arc::ptr_eq(&first.data, &again.data));
        let second = frames.commit(frames.begin(6).unwrap()).unwrap();
        assert!(!frames.generation_is(first.data.sequence));
        assert!(!frames.valid(&first));
        assert!(!frames.retire(first.data.sequence, true));
        assert!(frames.valid(&second));
        let third = frames.begin(6).unwrap();
        assert!(!Arc::ptr_eq(&first.data.world, &third.world));
        assert!(!frames.valid(&second));
    }

    #[test]
    fn retired_storage_recycles_only_when_the_last_reader_is_gone() {
        let frames = Publication::default();
        let first = frames.commit(frames.begin(6).unwrap()).unwrap();
        let address = Arc::as_ptr(&first.data.world);
        drop(first);
        drop(frames.commit(frames.begin(6).unwrap()));
        assert_eq!(Arc::as_ptr(&frames.begin(6).unwrap().world), address);
    }
}
