//! Page projections own the meaning of each button. The scene selects a
//! host and accepts only bindings published for the active GUI pass.
use super::super::{with_active_lease, DisplayedObjectId, HostWindowId, PublicationSeq, Roots, Selection};
use crate::drawing::actions::CurrentBinding;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use std::{cell::RefCell, collections::BTreeMap};

#[derive(Clone)]
pub(in crate::drawing::panels) struct DisplayedAction {
    pub binding: CurrentBinding,
    pub button: DisplayedObjectId,
    pub live: fn(&Memory, HostWindowId, DisplayedObjectId) -> Result<bool>,
}

struct Page {
    sequence: PublicationSeq,
    buttons: BTreeMap<DisplayedObjectId, DisplayedAction>,
}

thread_local! {
    static PAGES:RefCell<BTreeMap<HostWindowId,Page>>=const{RefCell::new(BTreeMap::new())};
}

pub(in crate::drawing::panels) fn retire(host: HostWindowId) {
    PAGES.with_borrow_mut(|pages| pages.remove(&host));
}

pub(in crate::drawing::panels) fn reset() {
    PAGES.take();
}

pub(in crate::drawing::panels) fn publish(host: HostWindowId, actions: impl IntoIterator<Item = DisplayedAction>) {
    let Some(sequence) = with_active_lease(|lease| lease.sequence()) else { return };
    let buttons = actions.into_iter().filter(|a| a.binding.host == host && !a.button.is_null()).map(|a| (a.button, a)).collect();
    PAGES.with_borrow_mut(|pages| pages.insert(host, Page { sequence, buttons }));
}

fn displayed(root: usize, owner: usize) -> Option<DisplayedAction> {
    let sequence = with_active_lease(|lease| lease.sequence())?;
    PAGES.with_borrow(|pages| {
        let page = pages.get(&HostWindowId::from_addr(root))?;
        if page.sequence != sequence {
            return None;
        }
        page.buttons.get(&DisplayedObjectId::from_addr(owner)).cloned()
    })
}

pub(super) fn entry(root: usize, owner: usize) -> Option<CurrentBinding> {
    Some(displayed(root, owner)?.binding)
}

pub(in crate::drawing::panels) fn live_entry(m: &Memory, roots: &Roots, selected: Selection, owner: usize) -> Result<Option<CurrentBinding>> {
    let Some(index) = selected.selected() else { return Ok(None) };
    let root = roots.pages[index];
    let Some(action) = displayed(root, owner) else { return Ok(None) };
    if !(action.live)(m, action.binding.host, action.button)? || entry(root, owner).as_ref() != Some(&action.binding) {
        return Ok(None);
    }
    Ok(Some(action.binding))
}

pub(super) fn unchanged(m: &Memory, roots: &Roots) -> bool {
    let Some(index) = roots.selected else { return true };
    let host = HostWindowId::from_addr(roots.pages[index]);
    let actions = PAGES.with_borrow(|pages| pages.get(&host).map(|page| page.buttons.values().cloned().collect::<Vec<_>>()));
    actions.is_none_or(|items| items.iter().all(|a| (a.live)(m, host, a.button) == Ok(true)))
}
