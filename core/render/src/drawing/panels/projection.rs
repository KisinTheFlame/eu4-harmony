//! Time prediction and live list layout may change between publications.
//! Page data and scripted demands need one complete pass per publication.
//! A local failure in one panel domain is isolated and logged without revoking
//! healthy sibling domains or blocking frame publication.
use super::{
    actions::time, on_gui_thread, ordered_root, outliner, scripted, topbar, uses_ordered_inputs, with_interface_session, IdlerId, PublicationLease,
    PublicationRoot,
};
use crate::drawing::alerts;
use eu4_harmony_core_native::memory::Memory;
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fmt::Display,
    sync::atomic::{AtomicU64, Ordering},
};

static ISOLATED_FAILURES: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static REPORTED_DOMAINS: RefCell<BTreeSet<(&'static str, u64, u64)>> = const { RefCell::new(BTreeSet::new()) };
}

pub(super) fn reset() {
    REPORTED_DOMAINS.with_borrow_mut(BTreeSet::clear);
}

#[cfg(test)]
fn isolated_failure_count() -> u64 {
    ISOLATED_FAILURES.load(Ordering::Acquire)
}

fn log_key(root: Option<PublicationRoot>) -> (u64, u64) {
    root.or_else(ordered_root).map_or((0, 0), |r| (r.session.get(), r.incarnation.get()))
}

pub(super) fn log_domain_failure(domain: &'static str, root: Option<PublicationRoot>, detail: impl Display) {
    let (session, incarnation) = log_key(root);
    let first = REPORTED_DOMAINS.with_borrow_mut(|seen| seen.insert((domain, session, incarnation)));
    if first {
        log!("drawing: {domain} projection failed: {detail}");
    }
}

pub(super) fn note_isolated_failure(domain: &'static str, root: Option<PublicationRoot>) {
    ISOLATED_FAILURES.fetch_add(1, Ordering::AcqRel);
    let (session, incarnation) = log_key(root);
    let first = REPORTED_DOMAINS.with_borrow_mut(|seen| seen.insert((domain, session, incarnation)));
    if first {
        log!("drawing: isolated {domain} projection failure");
    }
}

fn isolate_domain(domain: &'static str, root: PublicationRoot, current: &dyn Fn() -> bool, run: impl FnOnce() -> bool) -> bool {
    let ok = run();
    if !current() {
        return false;
    }
    if !ok {
        note_isolated_failure(domain, Some(root));
    }
    true
}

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
    if !alerts::prepare(m, idler) {
        log_domain_failure("alerts", None, "alert banner preparation failed");
        return false;
    }
    if let Some(Err(error)) = with_interface_session(|p| outliner::prepare(m, idler, p), || Ok(())) {
        log_domain_failure("outliner", None, error);
        return false;
    }
    true
}

pub(super) fn pages(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: impl Fn() -> bool) -> bool {
    let current = || valid() && !lease.is_revoked();
    if !current() {
        return false;
    }
    let root = lease.root();
    if idler != 0 {
        super::dialogs::messages::replay(m, idler);
        if !current() {
            return false;
        }
        type DomainPass = fn(&Memory, usize, &PublicationLease<'_>, &dyn Fn() -> bool) -> bool;
        let domains: [(&'static str, DomainPass); 10] = [
            ("development", super::development::reproject),
            ("governance", super::governance::reproject),
            ("foreign", super::foreign::reproject),
            ("internal", super::internal::reproject),
            ("mechanics", super::mechanics::reproject),
            ("provinces", super::provinces::reproject),
            ("units", super::units::reproject),
            ("builders", super::builders::reproject),
            ("dialogs", super::dialogs::reproject),
            ("leader confirmation", super::map_prompts::leader::reproject),
        ];
        for (domain, step) in domains {
            if !isolate_domain(domain, root, &current, || step(m, idler, lease, &current)) {
                return false;
            }
        }
        if !isolate_domain("lists", root, &current, || lists(m, idler)) {
            return false;
        }
    }
    if !current() {
        return false;
    }
    if !scripted::reproject(m, lease) && current() {
        note_isolated_failure("scripted", Some(root));
    }
    current()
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

    #[test]
    fn single_domain_fault_is_isolated_while_pass_remains_current_and_later_domains_still_run() {
        let _guard = test_publication_lock();
        reset();
        let bus = world_executor();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let before = isolated_failure_count();
        let mut ran_after_fault = false;
        assert!(isolate_domain("governance", root, &|| true, || false));
        assert!(isolate_domain("foreign", root, &|| true, || {
            ran_after_fault = true;
            true
        }));
        assert!(ran_after_fault);
        assert_eq!(isolated_failure_count(), before + 1);

        // Once the pass is cancelled (`current() == false`), isolation must not swallow cancellation.
        assert!(!isolate_domain("governance", root, &|| false, || false));
        assert_eq!(isolated_failure_count(), before + 1);
    }
}
