//! Local button behavior stays on the GUI thread. Release the registry
//! borrow before calling into a panel: a toggle may retire its own button.
use super::{actions::ApplyOutcome, on_gui_thread, world_executor, DisplayedObjectId, HostWindowId, IdlerId, PublishedReceiver};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub(in crate::drawing) const MAX_BUTTONS: usize = 16384;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalActionId(u64);

type Handler = dyn Fn(&Memory, IdlerId) -> Result<ApplyOutcome>;

thread_local! {
    static ACTIONS: RefCell<BTreeMap<LocalActionId, Rc<Handler>>> = const { RefCell::new(BTreeMap::new()) };
}

#[must_use]
pub struct PublishedLocalAction {
    id: LocalActionId,
    _receiver: PublishedReceiver,
    _gui: std::marker::PhantomData<Rc<()>>,
}

pub fn register(
    host: HostWindowId,
    button: DisplayedObjectId,
    callback: impl Fn(&Memory, IdlerId) -> Result<ApplyOutcome> + 'static,
) -> Option<PublishedLocalAction> {
    if !on_gui_thread() || ACTIONS.with_borrow(|a| a.len() >= MAX_BUTTONS) {
        return None;
    }
    let id = LocalActionId(world_executor().next_binding_lifetime().get());
    let receiver = PublishedReceiver::local(host, button, id)?;
    ACTIONS.with_borrow_mut(|a| a.insert(id, Rc::new(callback)));
    Some(PublishedLocalAction { id, _receiver: receiver, _gui: std::marker::PhantomData })
}

impl Drop for PublishedLocalAction {
    fn drop(&mut self) {
        let _ = ACTIONS.try_with(|actions| actions.borrow_mut().remove(&self.id));
    }
}

pub(in crate::drawing) fn invoke(id: LocalActionId, m: &Memory, idler: IdlerId) -> Result<ApplyOutcome> {
    if on_gui_thread() {
        if let Some(run) = ACTIONS.with_borrow(|a| a.get(&id).cloned()) {
            let outcome = run(m, idler)?;
            if outcome == ApplyOutcome::Rebuild {
                // A local filter or sort can change the page while paused.
                super::pass::invalidate_projection();
                super::staged::bump_gui_reuse_epoch();
            }
            return Ok(outcome);
        }
    }
    Ok(ApplyOutcome::Handled)
}

pub(super) fn reset() {
    ACTIONS.take();
}
