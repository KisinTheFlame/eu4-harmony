//! One handoff for the map, GUI values and window placements. A
//! draft is invisible until the last world callback has returned. Native
//! resources are revocable, so a surviving reader cannot authorize a draw.
use super::{flags, icons, snapshot::WorldSnapshot, Origin, SceneInput};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{
    marker::PhantomData,
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Default)]
pub(super) struct Draft {
    pub idler: usize,
    pub sequence: u64,
    pub world: Arc<WorldSnapshot>,
    pub origin: Option<Origin>,
    #[cfg(feature = "dev")]
    pub world_sequence: u64,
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
    draft: Option<Draft>,
    current: Option<Arc<Draft>>,
    // Alternate value storage so the previous mesh bindings can be live
    // while their replacements are being copied.
    spare: Option<Draft>,
    retry_inline: bool,
}

#[derive(Default)]
pub(super) struct Publication {
    state: Mutex<State>,
    // Advance only under the state lock. A native callback can check
    // revocation without taking that lock under a device or font lock.
    pub generation: AtomicU64,
}

impl Publication {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn begin(&self, idler: usize) -> Option<Draft> {
        let mut state = self.state();
        if state.retry_inline {
            return None;
        }
        let sequence = self.advance();
        state.draft = None;
        let mut next = state.spare.take().unwrap_or_default();
        if let Some(mut old) = state.current.take().and_then(Arc::into_inner) {
            old.icons = icons::Snapshot::default();
            old.input = SceneInput::default();
            state.spare = Some(old);
        }
        next.idler = idler;
        next.sequence = sequence;
        next.origin = None;
        #[cfg(feature = "dev")]
        {
            next.world_sequence = sequence;
        }
        if Arc::get_mut(&mut next.world).is_none() {
            next.world = Arc::default();
        }
        Some(next)
    }

    /// Withdraw the old controls before calling any native GUI code.
    /// Only the world and its exact marker batch may cross this handoff.
    pub fn refresh(&self, frame: &Frame) -> Option<Draft> {
        let mut state = self.state();
        let source = state.current.as_ref().filter(|current| Arc::ptr_eq(current, &frame.data))?;
        let draft = Draft {
            sequence: self.advance(),
            idler: source.idler,
            origin: source.origin,
            world: source.world.clone(),
            icons: source.icons.clone(),
            #[cfg(feature = "dev")]
            world_sequence: source.world_sequence,
            flags: Default::default(),
            input: Default::default(),
        };
        state.current = None;
        Some(draft)
    }

    fn advance(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::Release).wrapping_add(1)
    }

    pub fn owns(&self, draft: &Draft) -> bool {
        self.current_generation(draft.sequence)
    }

    pub fn current_generation(&self, sequence: u64) -> bool {
        self.generation.load(Ordering::Acquire) == sequence
    }

    pub fn stage(&self, draft: Draft) -> bool {
        let mut state = self.state();
        if !self.owns(&draft) {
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
        if !self.owns(&draft) {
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
        if !self.current_generation(sequence) {
            return false;
        }
        self.advance();
        *state = State { retry_inline, ..State::default() };
        true
    }

    pub fn clear(&self) {
        let mut state = self.state();
        self.advance();
        *state = State::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_capture_and_borrowed_readers_cannot_cross_a_reset_or_reused_address() {
        let frames = Publication::default();
        let old = frames.begin(6).unwrap();
        assert!(frames.current_generation(old.sequence));
        frames.clear();
        assert!(!frames.current_generation(old.sequence));
        assert!(!frames.stage(old));
        assert!(frames.stage(frames.begin(6).unwrap()));
        assert!(frames.current().is_none());
        let draft = frames.take().unwrap();
        frames.clear();
        assert!(frames.commit(draft).is_none());
        let first = frames.commit(frames.begin(6).unwrap()).unwrap();
        assert!(frames.current_generation(first.data.sequence));
        let again = frames.acquire(6, None, false).unwrap();
        assert!(Arc::ptr_eq(&first.data, &again.data));
        let second = frames.commit(frames.begin(6).unwrap()).unwrap();
        assert!(!frames.current_generation(first.data.sequence));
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
