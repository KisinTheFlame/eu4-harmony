use super::*;
pub(super) static GUI_EPOCH: AtomicU64 = AtomicU64::new(1);

/// Tracks whether the current prepared draw may reuse the GUI draw list built
/// on an earlier frame. Uses `Cell` (never `RefCell`) because the game's
/// `0x8183b0` draw hook re-enters [`can_reuse_gui_lists`] synchronously from
/// inside [`draw_prepared`].
#[derive(Default)]
pub(super) struct GuiReuseState {
    pub(super) current: Cell<Option<(u64, u64, bool)>>,
    pub(super) walked: Cell<Option<(usize, u64, u64, bool)>>,
}

impl GuiReuseState {
    pub(super) const fn new() -> Self {
        Self { current: Cell::new(None), walked: Cell::new(None) }
    }

    pub(super) fn begin_frame(&self, seq: u64, epoch: u64, dirty: bool) {
        if dirty {
            self.walked.set(None);
        }
        self.current.set(Some((seq, epoch, dirty)));
    }

    pub(super) fn end_frame(&self) {
        self.current.set(None);
    }

    pub(super) fn can_reuse(&self, graphics: usize, other_camera: bool) -> bool {
        let Some((seq, epoch, dirty)) = self.current.get() else {
            return false;
        };
        if !dirty && self.walked.get() == Some((graphics, seq, epoch, other_camera)) {
            return true;
        }
        self.walked.set(Some((graphics, seq, epoch, other_camera)));
        false
    }
}

thread_local! {
    pub(super) static PREPARED_EPOCH: Cell<u64> = const { Cell::new(0) };
    pub(super) static GUI_REUSE: GuiReuseState = const { GuiReuseState::new() };
}

/// Drop rejected frame resources and force the next GUI pass to reproject.
pub(in crate::drawing) fn invalidate() {
    FRAMES.clear();
    panels::invalidate_device();
    resources::reset();
    snapshot::clear_frame();
}

pub(in crate::drawing) fn bump_gui_reuse_epoch() {
    GUI_EPOCH.fetch_add(1, Ordering::Release);
}

pub(super) fn refresh_scene(m: &Memory, moved: bool) -> Result<()> {
    let epoch = GUI_EPOCH.load(Ordering::Acquire);
    if panels::take_rebuild() || moved || panels::projected() || PREPARED_EPOCH.get() != epoch {
        PREPARED_EPOCH.set(0);
        GUI_REUSE.with(|r| r.walked.set(None));
        crate::drawing::gui::release_projection(m);
        crate::drawing::prepare_scene(m)?;
        PREPARED_EPOCH.set(epoch);
    }
    Ok(())
}

pub(in crate::drawing) fn can_reuse_gui_lists(graphics: usize, other_camera: bool) -> bool {
    GUI_REUSE.with(|reuse| {
        if panels::projected() {
            // A local slide changes the walk even at a fixed camera.
            reuse.walked.set(None);
            return false;
        }
        reuse.can_reuse(graphics, other_camera)
    })
}
