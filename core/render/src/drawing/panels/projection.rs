//! Time prediction and live list layout may change between publications.
//! Page data and scripted demands need one complete pass per publication.
use super::{actions::time, economy, on_gui_thread, outliner, scripted, topbar, uses_ordered_inputs, with_interface_session, IdlerId, PublicationLease};
use crate::drawing::alerts;
use eu4_harmony_core_native::memory::Memory;

pub(super) fn controls(m: &Memory, idler: IdlerId, lease: &PublicationLease<'_>) -> bool {
    if !uses_ordered_inputs() || time::multiplayer(m, idler.addr()) {
        topbar::invalidate();
        time::invalidate();
        return true;
    }
    topbar::project(m, idler, lease) && !lease.is_revoked() && time::project(m, idler, lease)
}

pub(super) fn lists(m: &Memory, idler: usize) -> bool {
    if !on_gui_thread() || !uses_ordered_inputs() || idler == 0 {
        return true;
    }
    if !alerts::prepare(m, idler) || with_interface_session(|p| outliner::prepare(m, idler, p), || Ok(())) != Some(Ok(())) {
        return false;
    }
    true
}

pub(super) fn pages(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: impl Fn() -> bool) -> bool {
    let current = || valid() && !lease.is_revoked();
    if idler != 0 && current() {
        super::dialogs::messages::replay(m, idler);
    }
    current()
        && (idler == 0
            || (economy::reproject(m, idler, lease).is_ok()
                && current()
                && super::development::reproject(m, idler, lease, &current)
                && current()
                && super::governance::reproject(m, idler, lease, &current)
                && current()
                && super::foreign::reproject(m, idler, lease, &current)
                && current()
                && super::internal::reproject(m, idler, lease, &current)
                && current()
                && super::mechanics::reproject(m, idler, lease, &current)
                && current()
                && super::provinces::reproject(m, idler, lease, &current)
                && current()
                && super::units::reproject(m, idler, lease, &current)
                && current()
                && super::builders::reproject(m, idler, lease, &current)
                && current()
                && super::dialogs::reproject(m, idler, lease, &current)
                && current()
                && lists(m, idler)))
        && valid()
        && scripted::reproject(m, lease)
        && valid()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::{test_publication_lock, world_executor, Revision, SessionId, Tag, Viewer};

    #[test]
    fn a_retired_pass_cannot_complete_projection() {
        let _guard = test_publication_lock();
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let lease = bus.acquire().unwrap();
        let m = Memory { base: 0 };
        assert!(pages(&m, 0, &lease, || true));
        assert!(!pages(&m, 0, &lease, || false));
        bus.reset_world(true);
        assert!(!pages(&m, 0, &lease, || true));
    }
}
