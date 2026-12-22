//! Published text follows the displayed frame, even when a newer publication is available.
use super::{on_gui_thread, pass, DisplayedObjectId, HostWindowId, PublicationSeq, TooltipContent};
use crate::drawing::publication::{HoverContent, MAX_PUBLICATION_VARIABLE_BYTES};
use std::{cell::RefCell, collections::BTreeMap};

pub(super) fn empty(out: usize) -> usize {
    use eu4_harmony_core_native::{hooked_memory, objects::gui::functions::EMPTY_TOOLTIP};
    EMPTY_TOOLTIP.call(&hooked_memory(), [out]).unwrap_or(out)
}
const MAX_HOSTS: usize = 256;
const MAX_ELEMENTS: usize = 16384;

struct Host {
    sequence: PublicationSeq,
    elements: BTreeMap<DisplayedObjectId, HoverContent>,
    bytes: usize,
}

thread_local! {
    static HOSTS: RefCell<BTreeMap<HostWindowId, Host>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn publish_host(host: HostWindowId, sequence: PublicationSeq, elements: BTreeMap<DisplayedObjectId, HoverContent>) -> bool {
    if !on_gui_thread() || host.is_null() {
        return false;
    }
    HOSTS.with_borrow_mut(|hosts| {
        hosts.remove(&host);
        if elements.is_empty() {
            return true;
        }
        if hosts.len() >= MAX_HOSTS || elements.len() + hosts.values().map(|h| h.elements.len()).sum::<usize>() > MAX_ELEMENTS {
            return false;
        }
        let bytes = elements.values().map(HoverContent::variable_bytes).sum::<usize>();
        if bytes + hosts.values().map(|h| h.bytes).sum::<usize>() > MAX_PUBLICATION_VARIABLE_BYTES {
            return false;
        }
        hosts.insert(host, Host { sequence, elements, bytes });
        true
    })
}

pub(super) fn retire_element(element: DisplayedObjectId) {
    HOSTS.with_borrow_mut(|hosts| {
        hosts.retain(|_, host| {
            if let Some(content) = host.elements.remove(&element) {
                host.bytes -= content.variable_bytes();
            }
            !host.elements.is_empty()
        });
    });
}

pub fn retire_host(host: HostWindowId) {
    HOSTS.with_borrow_mut(|hosts| hosts.remove(&host));
}

pub fn reset() {
    HOSTS.take();
}

pub fn lookup(hit: DisplayedObjectId) -> Option<TooltipContent> {
    let sequence = pass::display_sequence()?;
    HOSTS.with_borrow(|hosts| hosts.values().filter(|h| h.sequence == sequence).find_map(|h| h.elements.get(&hit).cloned().map(Into::into)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::{test_publication_lock, world_executor, GameText, GuiPassGuard, Revision, SessionId, Tag, Viewer};
    use eu4_harmony_core_native::memory::Memory;

    #[test]
    fn text_is_only_visible_at_its_displayed_sequence() {
        let _guard = test_publication_lock();
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let seq = bus.acquire().unwrap().sequence();
        let host = HostWindowId::from_addr(1);
        let hit = DisplayedObjectId::from_addr(2);
        let content = HoverContent::new(GameText::from_bytes(b"tax").unwrap(), GameText::empty());
        let publish = || assert!(publish_host(host, seq, BTreeMap::from([(hit, content.clone())])));
        let m = Memory { base: 0 };
        let pass = GuiPassGuard::enter(&m, None);
        publish();
        assert_eq!(lookup(hit), Some(content.clone().into()));
        super::super::scripted_control_destroyed(hit);
        assert!(lookup(hit).is_none());
        publish();
        super::super::scripted_window_destroyed(host);
        assert!(lookup(hit).is_none());
        publish();
        drop(pass);
        bus.publish_initial(Revision::new(2), |_| Ok(())).unwrap();
        assert!(lookup(hit).is_some());
        let _pass = GuiPassGuard::enter(&m, None);
        assert!(lookup(hit).is_none());
        reset();
    }
}
