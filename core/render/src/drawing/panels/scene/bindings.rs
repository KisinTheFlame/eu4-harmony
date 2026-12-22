//! Page projections own the meaning of each button. The scene selects a
//! host and accepts only bindings published for the active GUI pass.
use super::super::{with_active_lease, BindingLifetime, DisplayedObjectId, HostWindowId, PublicationSeq, Roots, Selection};
use crate::drawing::actions::{BoundAction, Command, CurrentBinding};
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

fn still_live(m: &Memory, action: &DisplayedAction) -> Result<bool> {
    let host = action.binding.host;
    Ok((action.live)(m, host, action.button)? && entry(host.addr(), action.button.addr()).as_ref() == Some(&action.binding))
}

pub(in crate::drawing) fn current_page_action(m: &Memory, owner: DisplayedObjectId, lifetime: BindingLifetime) -> Option<BoundAction> {
    let sequence = with_active_lease(|lease| lease.sequence())?;
    let action = PAGES.with_borrow(|pages| {
        pages
            .values()
            .filter(|page| page.sequence == sequence)
            .filter_map(|page| page.buttons.get(&owner))
            .find(|action| action.binding.lifetime == lifetime)
            .cloned()
    })?;
    // The live lookup can reenter the GUI and retire this very page.
    if !still_live(m, &action).ok()? {
        return None;
    }
    let Command::Ready(order) = action.binding.command else { return None };
    Some(order)
}

pub(in crate::drawing::panels) fn live_entry(m: &Memory, roots: &Roots, selected: Selection, owner: usize) -> Result<Option<CurrentBinding>> {
    let Some(index) = selected.selected() else { return Ok(None) };
    let root = roots.pages[index];
    let Some(action) = displayed(root, owner) else { return Ok(None) };
    if !still_live(m, &action)? {
        return Ok(None);
    }
    Ok(Some(action.binding))
}

pub(super) fn unchanged(m: &Memory, roots: &Roots, selected: Option<usize>) -> bool {
    let Some(index) = selected else { return true };
    let host = HostWindowId::from_addr(roots.pages[index]);
    let actions = PAGES.with_borrow(|pages| pages.get(&host).map(|page| page.buttons.values().cloned().collect::<Vec<_>>()));
    actions.is_none_or(|items| items.iter().all(|a| (a.live)(m, host, a.button) == Ok(true)))
}
