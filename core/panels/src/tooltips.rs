//! Published text follows the displayed frame, even when a newer publication is available.
use super::{on_gui_thread, pass, DisplayedObjectId, GameText, HostWindowId, ProvinceId, PublicationRoot, PublicationSeq, TooltipContent};
use crate::publication::{HoverContent, MAX_PUBLICATION_VARIABLE_BYTES};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

pub(super) trait HoverSource {
    fn hover(&self) -> HoverContent;
}

impl HoverSource for GameText {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.clone(), GameText::empty())
    }
}

impl HoverSource for eu4_harmony_core_domain::Tip {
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
    use crate::publication::{ScriptedHostScope, ScriptedProvince};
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
    let _ = crate::host().host_window_hover(&m, HostWindowId::from_addr(window), out, hit_id, ScriptedHostScope::new(from, target, ScriptedProvince::NONE));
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
    highlights: BTreeMap<DisplayedObjectId, Arc<[ProvinceId]>>,
    bytes: usize,
}

static HOSTS: Mutex<BTreeMap<HostWindowId, Host>> = Mutex::new(BTreeMap::new());

fn hosts() -> std::sync::MutexGuard<'static, BTreeMap<HostWindowId, Host>> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(feature = "dev")]
pub(super) fn host_windows() -> Vec<HostWindowId> {
    hosts().keys().copied().collect()
}

pub fn publish_host(host: HostWindowId, sequence: PublicationSeq, elements: BTreeMap<DisplayedObjectId, HoverContent>) -> bool {
    publish(host, Lifetime::Frame(sequence), elements, BTreeMap::new())
}

pub fn publish_host_with_highlights(
    host: HostWindowId,
    sequence: PublicationSeq,
    elements: BTreeMap<DisplayedObjectId, HoverContent>,
    highlights: BTreeMap<DisplayedObjectId, Arc<[ProvinceId]>>,
) -> bool {
    publish(host, Lifetime::Frame(sequence), elements, highlights)
}

pub fn publish_window_host(host: HostWindowId, root: PublicationRoot, elements: BTreeMap<DisplayedObjectId, HoverContent>) -> bool {
    publish(host, Lifetime::Window(root), elements, BTreeMap::new())
}

pub fn publish_window_host_with_highlights(
    host: HostWindowId,
    root: PublicationRoot,
    elements: BTreeMap<DisplayedObjectId, HoverContent>,
    highlights: BTreeMap<DisplayedObjectId, Arc<[ProvinceId]>>,
) -> bool {
    publish(host, Lifetime::Window(root), elements, highlights)
}

fn highlight_bytes(ids: &[ProvinceId]) -> usize {
    std::mem::size_of_val(ids)
}

fn publish(
    host: HostWindowId,
    lifetime: Lifetime,
    elements: BTreeMap<DisplayedObjectId, HoverContent>,
    highlights: BTreeMap<DisplayedObjectId, Arc<[ProvinceId]>>,
) -> bool {
    if !on_gui_thread() || host.is_null() {
        return false;
    }
    let mut hosts = hosts();
    hosts.remove(&host);
    if elements.is_empty() && highlights.is_empty() {
        return true;
    }
    let count = elements.len().saturating_add(highlights.len());
    let existing_count = hosts.values().map(|h| h.elements.len().saturating_add(h.highlights.len())).sum::<usize>();
    if hosts.len() >= MAX_HOSTS || count.saturating_add(existing_count) > MAX_ELEMENTS {
        return false;
    }
    let bytes = elements.values().map(HoverContent::variable_bytes).sum::<usize>() + highlights.values().map(|ids| highlight_bytes(ids)).sum::<usize>();
    if bytes + hosts.values().map(|h| h.bytes).sum::<usize>() > MAX_PUBLICATION_VARIABLE_BYTES {
        return false;
    }
    hosts.insert(host, Host { lifetime, elements, highlights, bytes });
    true
}

pub(super) fn retire_element(element: DisplayedObjectId) {
    hosts().retain(|_, host| {
        if let Some(content) = host.elements.remove(&element) {
            host.bytes -= content.variable_bytes();
        }
        if let Some(ids) = host.highlights.remove(&element) {
            host.bytes -= highlight_bytes(&ids);
        }
        !host.elements.is_empty() || !host.highlights.is_empty()
    });
}

pub fn retire_host(host: HostWindowId) {
    hosts().remove(&host);
}

pub fn reset() {
    hosts().clear();
}

fn host_visible(lifetime: &Lifetime, sequence: Option<PublicationSeq>, root: Option<PublicationRoot>) -> bool {
    match lifetime {
        Lifetime::Frame(seq) => sequence == Some(*seq),
        Lifetime::Window(origin) => root.is_some_and(|r| r.same_context(origin)),
    }
}

pub fn lookup(hit: DisplayedObjectId) -> Option<TooltipContent> {
    if !on_gui_thread() {
        return None;
    }
    let sequence = pass::display_sequence();
    let root = pass::projected_root().or_else(super::ordered_root);
    hosts().values().find_map(|host| {
        let content = host.elements.get(&hit)?;
        host_visible(&host.lifetime, sequence, root).then(|| content.clone().into())
    })
}

pub fn lookup_provinces(hit: DisplayedObjectId) -> Option<Arc<[ProvinceId]>> {
    if !on_gui_thread() {
        return None;
    }
    let sequence = pass::display_sequence();
    let root = pass::projected_root().or_else(super::ordered_root);
    hosts().values().find_map(|host| {
        let ids = host.highlights.get(&hit)?;
        host_visible(&host.lifetime, sequence, root).then(|| Arc::clone(ids))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{panel_bus, test_publication_lock, GameText, GuiPassGuard, Revision, SessionId, Tag, Viewer};
    use eu4_harmony_core_native::memory::Memory;

    #[test]
    fn window_text_follows_the_viewer_until_retirement() {
        let _guard = test_publication_lock();
        let bus = panel_bus();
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
        let bus = panel_bus();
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

    #[test]
    fn province_highlights_follow_host_sequence_and_retire_with_element_or_host() {
        let _guard = test_publication_lock();
        let bus = panel_bus();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let seq = bus.acquire().unwrap().sequence();
        let host = HostWindowId::from_addr(11);
        let hit = DisplayedObjectId::from_addr(12);
        let targets: Arc<[ProvinceId]> = Arc::from([151, 183].map(|id| ProvinceId::new(id).unwrap()));
        let m = Memory { base: 0 };
        let pass = GuiPassGuard::enter(&m, None);
        assert!(publish_host_with_highlights(host, seq, BTreeMap::new(), BTreeMap::from([(hit, Arc::clone(&targets))])));
        assert_eq!(lookup_provinces(hit).as_deref(), Some(&*targets));
        retire_element(hit);
        assert!(lookup_provinces(hit).is_none());
        assert!(publish_host_with_highlights(host, seq, BTreeMap::new(), BTreeMap::from([(hit, Arc::clone(&targets))])));
        retire_host(host);
        assert!(lookup_provinces(hit).is_none());
        assert!(publish_host_with_highlights(host, seq, BTreeMap::new(), BTreeMap::from([(hit, Arc::clone(&targets))])));
        drop(pass);
        bus.publish_initial(Revision::new(2), |_| Ok(())).unwrap();
        let _pass = GuiPassGuard::enter(&m, None);
        assert!(lookup_provinces(hit).is_none());
        reset();
    }

    #[test]
    fn off_gui_retire_host_and_element_remove_published_tips() {
        let _guard = test_publication_lock();
        let bus = panel_bus();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let seq = bus.acquire().unwrap().sequence();
        let m = Memory { base: 0 };
        let _pass = GuiPassGuard::enter(&m, None);
        let host = HostWindowId::from_addr(41);
        let hit_a = DisplayedObjectId::from_addr(42);
        let hit_b = DisplayedObjectId::from_addr(43);
        let tip = HoverContent::new(GameText::from_bytes(b"cross-thread").unwrap(), GameText::empty());
        assert!(publish_host(host, seq, BTreeMap::from([(hit_a, tip.clone()), (hit_b, tip.clone())])));
        assert!(lookup(hit_a).is_some() && lookup(hit_b).is_some());

        std::thread::spawn(move || {
            assert!(!on_gui_thread());
            retire_element(hit_a);
        })
        .join()
        .unwrap();
        assert!(lookup(hit_a).is_none() && lookup(hit_b).is_some());

        std::thread::spawn(move || {
            assert!(!on_gui_thread());
            retire_host(host);
        })
        .join()
        .unwrap();
        assert!(lookup(hit_b).is_none());
    }
}
