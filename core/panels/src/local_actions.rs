//! Local button behavior stays on the GUI thread. Release the registry
//! borrow before calling into a panel: a toggle may retire its own button.
use super::{actions::ApplyOutcome, on_gui_thread, panel_bus, DisplayedObjectId, HostWindowId, IdlerId, PublishedReceiver};
#[cfg(test)]
use crate::host::PanelBus as _;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub const MAX_BUTTONS: usize = 16384;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalActionId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalAction {
    Registered(LocalActionId),
    Unit(crate::publication::MapUnitId),
    Province(crate::publication::ProvinceId),
    Flagship(crate::publication::ProvinceId),
    TradeNode(eu4_harmony_core_domain::alerts::TradeNodeId),
}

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
    let id = LocalActionId(panel_bus().next_binding_lifetime().get());
    let receiver = PublishedReceiver::local(host, button, LocalAction::Registered(id))?;
    ACTIONS.with_borrow_mut(|a| a.insert(id, Rc::new(callback)));
    Some(PublishedLocalAction { id, _receiver: receiver, _gui: std::marker::PhantomData })
}

impl Drop for PublishedLocalAction {
    fn drop(&mut self) {
        let _ = ACTIONS.try_with(|actions| actions.borrow_mut().remove(&self.id));
    }
}

pub fn invoke(action: LocalAction, m: &Memory, idler: IdlerId) -> Result<ApplyOutcome> {
    if !on_gui_thread() {
        return Ok(ApplyOutcome::Handled);
    }
    let outcome = if let LocalAction::Registered(id) = action {
        let Some(run) = ACTIONS.with_borrow(|a| a.get(&id).cloned()) else { return Ok(ApplyOutcome::Handled) };
        run(m, idler)?
    } else {
        super::with_active_lease(|lease| {
            let p = lease.publication();
            match action {
                LocalAction::Unit(unit) => crate::host().select_map_unit(p.root(), unit),
                LocalAction::Province(id) => super::provinces::select_province_on_gui(m, idler.addr(), p, id)?,
                LocalAction::Flagship(id) => {
                    super::builders::pick_flagship(m, idler.addr(), lease, id)?;
                }
                LocalAction::TradeNode(id) => super::provinces::open_trade_node_on_gui(m, idler.addr(), p, id)?,
                LocalAction::Registered(_) => unreachable!(),
            }
            Ok(ApplyOutcome::Rebuild)
        })
        .unwrap_or(Ok::<_, String>(ApplyOutcome::Handled))?
    };
    if outcome == ApplyOutcome::Rebuild {
        super::pass::invalidate_projection();
        crate::host().bump_gui_reuse_epoch();
    }
    Ok(outcome)
}

pub(super) fn reset() {
    ACTIONS.take();
}
