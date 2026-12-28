//! One handoff for the map, GUI values and window placements. A
//! draft is invisible until the last world callback has returned. Native
//! resources are revocable, so a surviving reader cannot authorize a draw.
use super::{flags, icons, snapshot::WorldSnapshot, Origin, SceneInput};
use crate::drawing::publication::{world_executor, DeviceGeneration, PublicationLease, PublicationRoot, PublicationSeq};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{
    marker::PhantomData,
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FrameSource {
    pub root: PublicationRoot,
    pub publication: PublicationSeq,
    pub device: DeviceGeneration,
}

impl FrameSource {
    // A pure read can advance the sequence without changing any map input.
    pub(super) fn accepts(&self, root: PublicationRoot, device: DeviceGeneration) -> bool {
        self.device == device && self.root == root
    }
}

/// Pin nested GUI passes to the publication used for validation. Never keep
/// the ring slot between frames, including while waiting for simulation.
pub(super) struct SceneLease(Option<PublicationLease<'static>>);

impl SceneLease {
    pub fn acquire() -> eu4_harmony_core_base::Result<Self> {
        if !super::panels::uses_ordered_inputs() {
            return Ok(Self(None));
        }
        let lease = world_executor().acquire().ok_or("no published world")?;
        Ok(Self(Some(lease)))
    }

    pub fn published(&self) -> Option<&crate::drawing::publication::Publication> {
        self.0.as_ref().map(|lease| lease.publication())
    }

    pub fn source(&self) -> eu4_harmony_core_base::Result<Option<FrameSource>> {
        let Some(lease) = &self.0 else { return Ok(None) };
        let bus = world_executor();
        let device = bus.device_generation();
        if bus.active_context().is_none_or(|c| !c.root().same_context(&lease.root()) || c.revision < lease.root().revision) || lease.is_revoked() {
            return Err("world changed during frame preparation".into());
        }
        Ok(Some(FrameSource { root: lease.root(), publication: lease.sequence(), device }))
    }

    pub fn check(&self, draft: &Draft) -> eu4_harmony_core_base::Result<()> {
        match (draft.source, self.source()?) {
            (None, None) => Ok(()),
            (Some(source), Some(current)) if source.accepts(current.root, current.device) => Ok(()),
            _ => Err("prepared map belongs to another world or device".into()),
        }
    }

    pub fn check_handoff(&self, draft: &Draft) -> eu4_harmony_core_base::Result<()> {
        match (draft.source, self.source()?) {
            (None, None) => Ok(()),
            (Some(source), Some(current))
                if source.device == current.device && source.root.same_context(&current.root) && current.root.revision >= source.root.revision =>
            {
                Ok(())
            }
            _ => Err("prepared map belongs to another world or device".into()),
        }
    }
}

#[derive(Default)]
pub(super) struct Draft {
    pub source: Option<FrameSource>,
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

    #[cfg(feature = "dev")]
    pub(in crate::drawing) fn publication_sequence(&self) -> u64 {
        self.data.source.map_or(self.data.sequence, |s| s.publication.get())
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
        next.source = None;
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
            source: source.source,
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

    pub fn matching(&self, idler: usize, root: PublicationRoot, device: DeviceGeneration) -> Option<Frame> {
        self.current().filter(|frame| frame.idler() == idler && frame.data.source.is_some_and(|s| s.accepts(root, device)))
    }

    pub fn active(&self) -> bool {
        self.state().current.is_some()
    }

    #[cfg(feature = "dev")]
    pub fn published_sequence(&self) -> Option<u64> {
        self.current().map(|frame| frame.publication_sequence())
    }

    pub fn current(&self) -> Option<Frame> {
        let data = self.state().current.clone()?;
        Some(Frame { data, _main: PhantomData })
    }

    pub fn acquire(&self, idler: usize, must_draw_here: bool) -> Option<Frame> {
        if must_draw_here {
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
    fn picking_uses_only_the_current_draft_while_preparing_controls() {
        use super::super::{picking_models, DraftPicking, Models, PickingGuard};
        use crate::drawing::publication::{Revision, SessionId, Viewer, ViewerSerial, WorldIncarnation};
        let _lock = crate::drawing::panels::test_publication_lock();
        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(eu4_harmony_core_world::Tag(1)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(7),
        };
        let device = world_executor().device_generation();
        let source = FrameSource { root, publication: PublicationSeq::new(2), device };
        let models = Arc::new(Models::new());
        let enter = |source| PickingGuard::enter(DraftPicking { idler: 61, source, models: Some(models.clone()) });
        {
            let _outer = enter(source);
            assert!(Arc::ptr_eq(&picking_models(61, root).unwrap(), &models));
            assert!(picking_models(62, root).is_none());
            assert!(picking_models(61, PublicationRoot { revision: root.revision.next(), ..root }).is_none());
            {
                let _inner = enter(FrameSource { device: device.next(), ..source });
                assert!(picking_models(61, root).is_none());
            }
            assert!(picking_models(61, root).is_some());
        }
        assert!(picking_models(61, root).is_none());
    }

    #[test]
    fn picking_keeps_only_the_captured_world_across_interface_refreshes() {
        use crate::drawing::publication::{Revision, SessionId, Viewer, ViewerSerial, WorldIncarnation};
        use eu4_harmony_core_world::Tag;
        let frames = Publication::default();
        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(Tag(1)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(7),
        };
        let device = DeviceGeneration::new(1);
        let mut draft = frames.begin(6).unwrap();
        let source = FrameSource { root, publication: PublicationSeq::new(2), device };
        draft.source = Some(source);
        let first = frames.commit(draft).unwrap();
        let refreshed = frames.commit(frames.refresh(&first).unwrap()).unwrap();
        let pure = FrameSource { publication: source.publication.next(), ..source };
        let picked = frames.matching(6, pure.root, pure.device).unwrap();
        assert_eq!(picked.data.source, Some(source));
        assert!(frames.valid(&refreshed));
        assert!(Arc::ptr_eq(&picked.data.world, &first.data.world));
        for stale in [
            PublicationRoot { revision: root.revision.next(), ..root },
            PublicationRoot { viewer: Viewer::Player(Tag(2)), viewer_serial: ViewerSerial::new(2), ..root },
            PublicationRoot { viewer_serial: ViewerSerial::new(3), ..root },
            PublicationRoot { incarnation: root.incarnation.next(), ..root },
        ] {
            assert!(frames.matching(6, stale, device).is_none());
        }
        assert!(frames.matching(6, root, device.next()).is_none());
        frames.clear();
        assert!(frames.matching(6, root, device).is_none());
    }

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
        let again = frames.acquire(6, false).unwrap();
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

    #[test]
    fn handoff_accepts_a_newer_revision_only_within_the_same_context_and_device() {
        use crate::drawing::panels::test_publication_lock;
        use crate::drawing::publication::{Revision, SessionId, Viewer};
        use eu4_harmony_core_world::Tag;
        let _guard = test_publication_lock();
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let r2 = bus.publish_initial(Revision::new(2), |_| Ok(())).unwrap();
        let device = bus.device_generation();
        let mut draft = Draft { source: Some(FrameSource { root: r2, publication: PublicationSeq::new(1), device }), ..Default::default() };
        assert!(SceneLease::acquire().unwrap().check_handoff(&draft).is_ok());

        bus.publish_initial(Revision::new(3), |_| Ok(())).unwrap();
        let newer = SceneLease::acquire().unwrap();
        assert!(newer.check(&draft).is_err());
        assert!(newer.check_handoff(&draft).is_ok());

        draft.source = Some(FrameSource { root: PublicationRoot { revision: Revision::new(4), ..r2 }, publication: PublicationSeq::new(1), device });
        assert!(newer.check_handoff(&draft).is_err());

        draft.source = Some(FrameSource { root: r2, publication: PublicationSeq::new(1), device: device.next() });
        assert!(newer.check_handoff(&draft).is_err());

        bus.switch_viewer(true, Viewer::Player(Tag(2))).unwrap();
        bus.publish_initial(Revision::new(5), |_| Ok(())).unwrap();
        draft.source = Some(FrameSource { root: r2, publication: PublicationSeq::new(1), device });
        assert!(SceneLease::acquire().unwrap().check_handoff(&draft).is_err());
    }

    #[test]
    fn unrevoked_publication_stays_drawable_and_interactive_while_next_revision_builds() {
        use super::super::{has_active_frame, FRAMES};
        use crate::drawing::panels::test_publication_lock;
        use crate::drawing::publication::{Revision, SessionId, SimulationWork, Viewer};
        use eu4_harmony_core_world::Tag;

        let _guard = test_publication_lock();
        FRAMES.clear();
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let r1 = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let source_r1 = {
            let lease_r1 = SceneLease::acquire().unwrap();
            lease_r1.source().unwrap().unwrap()
        };
        assert_eq!(source_r1.root, r1);

        let mut draft_r1 = FRAMES.begin(77).unwrap();
        draft_r1.source = Some(source_r1);
        let _frame_r1 = FRAMES.commit(draft_r1).unwrap();
        assert!(has_active_frame(77));

        // Simulation marks revision 2 dirty and checks out a build slot while
        // R1 remains the latest published slot. GUI draw and input checks on R1
        // must stay uninterrupted until R2 actually commits.
        bus.note_world_dirty(Revision::new(2));
        assert_eq!(bus.active_context().unwrap().revision, Revision::new(2));
        let in_flight = bus.receive_simulation().expect("dirty revision capture");
        let SimulationWork::PureDemand(mut task) = in_flight.work else { panic!("expected pure demand capture") };
        {
            let during_build = SceneLease::acquire().unwrap();
            assert_eq!(during_build.source().unwrap(), Some(source_r1));
            assert!(during_build.check(&_frame_r1.data).is_ok());
            assert!(has_active_frame(77));
        }

        // Once R2 commits, the R1 frame no longer matches the active publication
        // until the GUI commits a draft prepared from R2.
        task.build.buffer.set_root_revision(Revision::new(2));
        bus.complete_simulation(in_flight.token, crate::drawing::publication::SimulationCompletion { build: Some(task.build), ..Default::default() });
        let after_commit = SceneLease::acquire().unwrap();
        let source_r2 = after_commit.source().unwrap().unwrap();
        assert_eq!(source_r2.root.revision, Revision::new(2));
        assert!(after_commit.check(&_frame_r1.data).is_err());
        assert!(!has_active_frame(77));

        let mut draft_r2 = FRAMES.begin(77).unwrap();
        draft_r2.source = Some(source_r2);
        let _frame_r2 = FRAMES.commit(draft_r2).unwrap();
        assert!(after_commit.check(&_frame_r2.data).is_ok());
        assert!(has_active_frame(77));

        // Context changes (viewer switch / world reset) invalidate immediately
        // even before the replacement publication finishes building.
        bus.switch_viewer(true, Viewer::Player(Tag(2))).unwrap();
        assert!(!has_active_frame(77));
        FRAMES.clear();
    }
}
