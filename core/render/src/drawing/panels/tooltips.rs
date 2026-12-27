//! Published text follows the displayed frame, even when a newer publication is available.
use super::{on_gui_thread, pass, DisplayedObjectId, GameText, HostWindowId, PublicationRoot, PublicationSeq, TooltipContent};
use crate::drawing::publication::{HoverContent, MAX_PUBLICATION_VARIABLE_BYTES};
use std::{cell::RefCell, collections::BTreeMap};

pub(super) trait HoverSource {
    fn hover(&self) -> HoverContent;
}

impl HoverSource for GameText {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.clone(), GameText::empty())
    }
}

impl HoverSource for eu4_harmony_core_world::domain::Tip {
    fn hover(&self) -> HoverContent {
        (&self.main, &self.delayed).hover()
    }
}

impl HoverSource for (&GameText, &GameText) {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.0.clone(), self.1.clone())
    }
}

impl HoverSource for HoverContent {
    fn hover(&self) -> HoverContent {
        self.clone()
    }
}

pub(super) trait TipSet {
    fn tip(&mut self, at: usize, source: &impl HoverSource);

    fn pair(&mut self, at: usize, main: &GameText, delayed: &GameText) {
        self.tip(at, &(main, delayed));
    }
}

impl TipSet for BTreeMap<DisplayedObjectId, HoverContent> {
    fn tip(&mut self, at: usize, source: &impl HoverSource) {
        // Empty text leaves the definition and its keyboard shortcut available.
        if at != 0 {
            let content = source.hover();
            if !content.is_empty() {
                self.insert(DisplayedObjectId::from_addr(at), content);
            }
        }
    }
}

pub(super) fn empty(out: usize) -> usize {
    use eu4_harmony_core_native::{hooked_memory, objects::gui::functions::EMPTY_TOOLTIP};
    EMPTY_TOOLTIP.call(&hooked_memory(), [out]).unwrap_or(out)
}

pub(super) fn owner_hover(owner: usize, root_offset: usize, out: usize, hit: usize, scope_offsets: Option<(usize, usize)>) -> usize {
    owner_hover_with_target(owner, root_offset, out, hit, scope_offsets, None)
}
pub(super) fn subject_hover(page: usize, out: usize, hit: usize) -> usize {
    owner_hover_with_target(page, super::ROOT, out, hit, None, Some(super::Tag::NONE))
}
fn owner_hover_with_target(
    owner: usize,
    root_offset: usize,
    out: usize,
    hit: usize,
    scope_offsets: Option<(usize, usize)>,
    target_override: Option<super::Tag>,
) -> usize {
    use crate::drawing::{
        publication::{ScriptedHostScope, ScriptedProvince},
        tooltip,
    };
    use eu4_harmony_core_native::{game_string, hooked_memory, objects::campaign::Tag};
    let out = empty(out);
    if !on_gui_thread() || hit == 0 {
        return out;
    }
    let m = hooked_memory();
    let hit_id = DisplayedObjectId::from_addr(hit);
    if let Some(tip) = lookup(hit_id) {
        let _ = game_string::append_checked(&m, out, &tip.main);
        let _ = game_string::append_checked(&m, out + game_string::OBJECT, &tip.delayed);
        let _ = m.write(out + 2 * game_string::OBJECT, &tip.flags);
        let [x, y] = tip.position.xy();
        let _ = m.write(out + 2 * game_string::OBJECT + 4, &x.to_ne_bytes());
        let _ = m.write(out + 2 * game_string::OBJECT + 8, &y.to_ne_bytes());
        return out;
    }
    if owner == 0 {
        return out;
    }
    let Ok(window) = m.ptr(owner + root_offset) else { return out };
    let Some(root) = super::ordered_root() else { return out };
    let viewer = root.viewer.seen_as();
    if window == 0 || !viewer.valid() {
        return out;
    }
    let (from, target) = match scope_offsets {
        Some((from_off, target_off)) => {
            let from = m.u64(owner + from_off).ok().map(Tag).filter(|t| t.valid()).unwrap_or(viewer);
            let target = m.u64(owner + target_off).ok().map(Tag).filter(|t| t.valid()).unwrap_or(viewer);
            (from, target)
        }
        None => (viewer, target_override.unwrap_or(viewer)),
    };
    let _ = tooltip::host_window_hover(&m, HostWindowId::from_addr(window), out, hit_id, ScriptedHostScope::new(from, target, ScriptedProvince::NONE));
    out
}

pub(super) fn country_hover(page: usize, out: usize, hit: usize, scope_offsets: Option<(usize, usize)>) -> usize {
    owner_hover(page, super::ROOT, out, hit, scope_offsets)
}
const MAX_HOSTS: usize = 256;
const MAX_ELEMENTS: usize = 16384;

enum Lifetime {
    Frame(PublicationSeq),
    Window(PublicationRoot),
}

struct Host {
    lifetime: Lifetime,
    elements: BTreeMap<DisplayedObjectId, HoverContent>,
    bytes: usize,
}

thread_local! {
    static HOSTS: RefCell<BTreeMap<HostWindowId, Host>> = const { RefCell::new(BTreeMap::new()) };
}

#[cfg(feature = "dev")]
pub(super) fn host_windows() -> Vec<HostWindowId> {
    HOSTS.with_borrow(|hosts| hosts.keys().copied().collect())
}

pub fn publish_host(host: HostWindowId, sequence: PublicationSeq, elements: BTreeMap<DisplayedObjectId, HoverContent>) -> bool {
    publish(host, Lifetime::Frame(sequence), elements)
}

pub fn publish_window_host(host: HostWindowId, root: PublicationRoot, elements: BTreeMap<DisplayedObjectId, HoverContent>) -> bool {
    publish(host, Lifetime::Window(root), elements)
}

fn publish(host: HostWindowId, lifetime: Lifetime, elements: BTreeMap<DisplayedObjectId, HoverContent>) -> bool {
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
        hosts.insert(host, Host { lifetime, elements, bytes });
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
    if !on_gui_thread() {
        return None;
    }
    let sequence = pass::display_sequence();
    let root = pass::projected_root().or_else(super::ordered_root);
    HOSTS.with_borrow(|hosts| {
        hosts.values().find_map(|host| {
            let content = host.elements.get(&hit)?;
            let visible = match host.lifetime {
                Lifetime::Frame(seq) => sequence == Some(seq),
                Lifetime::Window(origin) => root.is_some_and(|r| r.same_context(&origin)),
            };
            visible.then(|| content.clone().into())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::{test_publication_lock, world_executor, GameText, GuiPassGuard, Revision, SessionId, Tag, Viewer};
    use eu4_harmony_core_native::memory::Memory;

    #[test]
    fn window_text_follows_the_viewer_until_retirement() {
        let _guard = test_publication_lock();
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let m = Memory { base: 0 };
        let pass = GuiPassGuard::enter(&m, None);
        let origin = pass::projected_root().unwrap();
        let host = HostWindowId::from_addr(7);
        let hit = DisplayedObjectId::from_addr(8);
        let content = HoverContent::new(GameText::from_bytes(b"answer").unwrap(), GameText::empty());
        let publish = |root| assert!(publish_window_host(host, root, BTreeMap::from([(hit, content.clone())])));
        publish(origin);
        drop(pass);
        bus.publish_initial(Revision::new(2), |_| Ok(())).unwrap();
        let _pass = GuiPassGuard::enter(&m, None);
        assert_eq!(lookup(hit), Some(content.clone().into()));
        retire_element(hit);
        assert!(lookup(hit).is_none());
        publish(origin);
        retire_host(host);
        assert!(lookup(hit).is_none());
        for other in [
            PublicationRoot { viewer: Viewer::Player(Tag(2)), ..origin },
            PublicationRoot { incarnation: origin.incarnation.next(), ..origin },
            PublicationRoot { session: origin.session.next(), ..origin },
        ] {
            publish(other);
            assert!(lookup(hit).is_none());
        }
        publish(origin);
        reset();
        assert!(lookup(hit).is_none());
    }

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
