//! Keep a native event on the control the player actually saw. A
//! page can fail to open during replay or still be sliding into position.
//! Nested native list changes and unknown event sources remain native.
use super::{buttons, list, native, remove, MouseInput, Scene, EVENT_NEXT, HANDLED, MAX_EVENTS, PREVIOUS, REMOVED};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, objects::InGameIdler};
const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
use eu4_harmony_core_render::drawing::{interaction::input_lifetime, panels};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use buttons::Target;

impl Target {
    fn projected(self, m: &Memory) -> Result<bool> {
        if panels::visible(self.owner) == Some(true) {
            return Ok(true);
        }
        let mut node = self.node;
        for _ in 0..128 {
            if node == 0 {
                return Ok(false);
            }
            let owner = m.ptr(node + OWNER)?;
            if owner != 0 && panels::visible(owner) == Some(true) {
                return Ok(true);
            }
            node = m.ptr(node + native::PARENT)?;
        }
        Ok(false)
    }
}

// A text box, icon, or other transparent hit can precede a button. Compare
// the candidate chain in the same order, including the empty map case.
#[derive(Clone, PartialEq, Eq)]
enum Destination {
    Retired,
    Hits(Rc<[Target]>),
}

impl Destination {
    fn buttons(&self, mut resolve: impl FnMut(usize) -> Option<buttons::Press>) -> Rc<[buttons::Press]> {
        match self {
            Self::Hits(hits) => hits.iter().filter_map(|hit| resolve(hit.owner)).collect(),
            Self::Retired => Rc::default(),
        }
    }

    fn projected(&self, m: &Memory) -> Result<bool> {
        match self {
            Self::Retired => Ok(true),
            Self::Hits(hits) => {
                for hit in hits.iter() {
                    if hit.projected(m)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}

fn mouse_target(m: &Memory, scene: &Scene) -> Result<Destination> {
    native::move_cursor(m, scene.scene, scene.gui_cursor)?;
    let mut hits = Vec::new();
    for node in scene.hits(m)?.into_iter().rev() {
        let owner = m.ptr(node + OWNER)?;
        if native::visible_owner(m, owner)? {
            hits.push(Target { node, owner });
            if hits.len() == 1000 {
                break;
            }
        }
    }
    Ok(Destination::Hits(hits.into()))
}
#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub(super) struct Event {
    pub(super) node: usize,
    pub(super) kind: u32,
    button: u32,
}

// Collect first, before removing anything. A key is never a source of
// pointers: the idler's current list must supply every node we touch.
pub(super) fn input_events(m: &Memory, queue: usize) -> Result<Vec<Event>> {
    let count = m.i32(queue + list::COUNT)?;
    if !(0..=MAX_EVENTS as i32).contains(&count) || m.u8(queue + list::CHANGING)? != 0 {
        return Ok(Vec::new());
    }
    let mut node = m.ptr(queue + list::HEAD)?;
    let mut previous = 0;
    let mut events = Vec::new();
    for _ in 0..count {
        if node == 0 || m.ptr(node + PREVIOUS)? != previous || m.u8(node + REMOVED)? != 0 {
            return Ok(Vec::new());
        }
        if m.u32(node + MouseInput::DEVICE)? == MouseInput::MOUSE && m.u16(node + HANDLED)? == 0 {
            let kind = m.u32(node + MouseInput::KIND)?;
            let button = m.u32(node + MouseInput::BUTTON)?;
            if matches!(kind, 3..=5) && matches!(button, 1 | 2 | 4) {
                events.push(Event { node, kind, button });
            }
        }
        if m.u32(node + MouseInput::DEVICE)? == 1 && m.u16(node + HANDLED)? == 0 {
            events.push(Event { node, kind: 0, button: 0 });
        }
        previous = node;
        node = m.ptr(node + EVENT_NEXT)?;
    }
    if node != 0 || previous != m.ptr(queue + list::TAIL)? {
        events.clear();
    }
    Ok(events)
}

#[derive(Default)]
struct Pending {
    idler: usize,
    events: HashMap<Event, Reservation>,
}

struct Reservation {
    destination: Destination,
    projected: bool,
    buttons: Rc<[buttons::Press]>,
}

impl Reservation {
    fn new(destination: Destination) -> Self {
        Self { destination, projected: false, buttons: Rc::default() }
    }

    fn trace(&self, event: Event, result: &str) {
        let edge = match event.kind {
            0 => "shortcut",
            MouseInput::PRESSED => "press",
            4 => "release",
            _ => "other",
        };
        for press in self.buttons.iter() {
            press.trace(edge, result);
        }
    }

    fn valid(&self, m: &Memory, lost_navigation: bool) -> Result<bool> {
        if self.projected && lost_navigation {
            return Ok(false);
        }
        for press in self.buttons.iter() {
            if !press.still_bound(m)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

// The idler copies the list for secondary input only. The ordinary
// dispatcher receives these same nodes. Promote a press only after it
// actually reached the mouse dispatcher, and keep it across frames.
#[derive(Default)]
struct Native {
    queue: usize,
    reservations: HashMap<usize, Rc<[buttons::Press]>>,
    held: [Option<Rc<[buttons::Press]>>; 2],
}

thread_local! {
    static PENDING: RefCell<Pending> = RefCell::default();
    static NATIVE: RefCell<Native> = RefCell::default();
}

pub(in super::super::super) fn forget_input() {
    PENDING.take();
    NATIVE.take();
}

pub(in super::super::super) fn batch_end(queue: usize) {
    NATIVE.with_borrow_mut(|n| {
        if n.queue == queue {
            n.reservations = HashMap::new();
        }
    })
}

pub(in super::super) fn native_edge(node: usize, kind: u32, right: bool) {
    NATIVE.with_borrow_mut(|n| {
        n.held[usize::from(right)] = if kind == MouseInput::PRESSED { n.reservations.remove(&node) } else { None };
    })
}

pub(in super::super) fn native_press(owner: usize, right: bool) -> Option<buttons::Press> {
    NATIVE.with_borrow(|n| n.held[usize::from(right)].as_ref()?.iter().find(|p| p.key == owner).cloned())
}

pub(in super::super) fn reserved(owner: usize, event: usize) -> Option<buttons::Press> {
    NATIVE.with_borrow(|n| n.reservations.get(&event)?.iter().find(|p| p.key == owner).cloned())
}

/// Full frames can deliver an input directly without a preceding staged pass.
/// Promote its actual recipients at the same native edge as reserved presses.
pub(in super::super) fn remember_press(event: usize, press: buttons::Press) {
    NATIVE.with_borrow_mut(|n| {
        let recipients = n.reservations.entry(event).or_default();
        let mut all = recipients.to_vec();
        all.push(press);
        *recipients = all.into();
    });
}

fn cancel(m: &Memory, scene: Option<&Scene>, right: bool) -> Result<()> {
    let native = NATIVE.with_borrow_mut(|n| n.held[usize::from(right)].take());
    buttons::cancel(m, scene, native.as_deref().unwrap_or_default(), right)
}

pub fn reserve_input(m: &Memory, idler: usize, retired: bool) -> Result<()> {
    let _pass = panels::GuiPassGuard::enter(m, Some(idler));
    let events = input_events(m, idler + InGameIdler::EVENTS)?;
    if events.is_empty() {
        return Ok(());
    }
    let captured = if retired { Ok(false) } else { capture(m, idler, &events) };
    if captured != Ok(true) && (retired || panels::projected()) {
        PENDING.with_borrow_mut(|pending| {
            if pending.idler != idler {
                *pending = Pending { idler, ..Default::default() };
            }
            for event in events {
                if pending.events.len() < MAX_EVENTS {
                    pending.events.entry(event).or_insert_with(|| Reservation::new(Destination::Retired));
                }
            }
        });
    }
    captured.map(|_| ())
}

fn capture(m: &Memory, idler: usize, events: &[Event]) -> Result<bool> {
    let Some(scene) = Scene::capture(m)? else { return Ok(false) };
    let mouse = mouse_target(m, &scene)?;
    let projected = panels::projected();
    let mouse_projected = projected && mouse.projected(m)?;
    let resolve = |owner| buttons::Press::resolve(m, idler, owner);
    let mut mouse_buttons = None;
    for &event in events {
        let destination = if event.kind == 0 { Destination::Hits(buttons::shortcut_targets(m, &scene, event.node)?.into()) } else { mouse.clone() };
        let buttons = match event.button {
            0 => destination.buttons(resolve),
            1 | 2 => mouse_buttons.get_or_insert_with(|| mouse.buttons(resolve)).clone(),
            _ => Rc::default(),
        };
        // A native page can also have an independent binding. Leave all
        // other input on that page entirely in the game's hands.
        if !projected && buttons.is_empty() {
            continue;
        }
        let on_page = if event.kind == 0 { projected && destination.projected(m)? } else { mouse_projected };
        PENDING.with_borrow_mut(|pending| {
            if pending.idler != idler {
                *pending = Pending { idler, ..Default::default() };
            }
            // Never let a new cursor retarget an earlier click.
            if pending.events.len() < MAX_EVENTS {
                pending.events.entry(event).or_insert_with(|| {
                    let reservation = Reservation { destination, projected: on_page, buttons };
                    reservation.trace(event, "reserved");
                    reservation
                });
            }
        });
    }
    Ok(true)
}

pub fn recheck_input(m: &Memory, idler: usize, lost_navigation: bool) -> Result<()> {
    let _pass = panels::GuiPassGuard::enter(m, Some(idler));
    let pending = PENDING.take();
    if pending.idler != idler || pending.events.is_empty() {
        return Ok(());
    }
    pending.check(m, idler + InGameIdler::EVENTS, lost_navigation, || {
        let Some(scene) = Scene::capture(m)? else { return Ok(None) };
        scene.rebuild(m)?;
        let mouse = mouse_target(m, &scene)?;
        Ok(Some((scene, mouse)))
    })
}

impl Pending {
    /// Losing the scene cannot turn an unverified action into a native
    /// click. Retire only reserved nodes before reporting the failure.
    fn check(&self, m: &Memory, queue: usize, lost_navigation: bool, prepare: impl FnOnce() -> Result<Option<(Scene, Destination)>>) -> Result<()> {
        let check = input_lifetime();
        let prepared = prepare();
        check()?;
        let Ok(Some((scene, mouse))) = &prepared else {
            self.retain(m, queue, None, |_| Ok(None), true)?;
            return prepared.map(|_| ());
        };
        self.retain(
            m,
            queue,
            Some(scene),
            |event| {
                if event.kind == 0 {
                    Ok(Some(Destination::Hits(buttons::shortcut_targets(m, scene, event.node)?.into())))
                } else {
                    Ok(Some(mouse.clone()))
                }
            },
            lost_navigation,
        )
    }

    fn retain(
        &self,
        m: &Memory,
        queue: usize,
        scene: Option<&Scene>,
        mut current: impl FnMut(Event) -> Result<Option<Destination>>,
        lost_navigation: bool,
    ) -> Result<()> {
        let mut error = None;
        let check = input_lifetime();
        let mut presses = HashMap::new();
        for event in input_events(m, queue)? {
            let Some(expected) = self.events.get(&event) else { continue };
            let valid = current(event).and_then(|now| {
                if now.as_ref() != Some(&expected.destination) {
                    return Ok(false);
                }
                expected.valid(m, lost_navigation)
            });
            check()?;
            expected.trace(
                event,
                match &valid {
                    Ok(true) => "accepted",
                    Err(_) => "error",
                    Ok(false) if lost_navigation && expected.projected => "navigation",
                    Ok(false) => "rejected",
                },
            );
            if valid == Ok(true) {
                if !expected.buttons.is_empty() {
                    presses.insert(event.node, expected.buttons.clone());
                }
            } else {
                if let Err(reason) = valid {
                    error = Some(reason)
                }
                remove(m, queue, event.node)?;
                check()?;
                if matches!(event.button, 1 | 2) && event.kind == 4 {
                    if let Err(reason) = cancel(m, scene, event.button == MouseInput::RIGHT) {
                        error = Some(reason)
                    }
                    check()?;
                }
            }
        }
        NATIVE.with_borrow_mut(|n| {
            n.queue = queue;
            n.reservations = presses;
        });
        error.map_or(Ok(()), Err)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_ordering::interaction::events::{
        tests::{button, list_of, release, wheel},
        NODE_SIZE,
    };
    use crate::window_ordering::interaction::pointer;
    use eu4_harmony_core_native::{
        game_heap,
        objects::{
            campaign::Tag,
            gui::{classes, globals},
            GuiButton, GuiElement,
        },
        test_image::{Image, Object},
    };
    use eu4_harmony_core_render::drawing::{
        interaction::war_taxes,
        panels::{test_publication_lock, world_executor, GuiPassGuard, PublishedPlayerState, Revision, SessionId, SpriteFrame, Viewer, WarTaxesSnapshot},
    };

    #[test]
    fn a_native_click_and_shortcut_keep_the_original_order_across_replay_and_release() {
        let _pub_lock = test_publication_lock();
        let image = Image::new();
        image.function(game_heap::DELETE.rva(), release as *const ());
        let m = image.memory();
        let player = Tag(0x0100_0001_0041_5246);
        let other_player = Tag(0x0100_0002_0047_4e45);
        let manager = Object::new(0x250).u8(buttons::ENABLE_SHORTCUTS, 1);
        image.u64(globals::MANAGER, manager.at() as u64);
        let control = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64).u8(GuiElement::VISIBLE, 1).u8(buttons::LEFT, 1).u32(GuiButton::KEY, 42);
        let owner = control.at();
        let node = Object::new(0x120).u64(OWNER, owner as u64);
        control.set(native::BUTTON_NODE, &node.at().to_le_bytes());
        let mouse = Destination::Hits(Rc::from([Target { owner, node: node.at() }]));
        let key = Destination::Hits(Rc::from([Target { owner, node: node.at() }]));
        let bus = world_executor();
        bus.install_world(true, SessionId::new(1).unwrap(), Viewer::Player(player)).unwrap();
        let guard = RefCell::new(None);
        let set_war_taxes_root = |viewer_tag: Tag, snap_actor: Tag, raised: bool| {
            guard.take();
            if bus.active_context().unwrap().viewer != Viewer::Player(viewer_tag) {
                bus.switch_viewer(true, Viewer::Player(viewer_tag)).unwrap();
            }
            let snap = WarTaxesSnapshot {
                actor: snap_actor,
                raised,
                frame: SpriteFrame::new(1 + i32::from(raised)),
                eligible: true,
                main_tooltip: Default::default(),
                delayed_tooltip: Default::default(),
            };
            bus.publish_initial(Revision::new(1), |b| {
                b.set_player(PublishedPlayerState { session_sender: viewer_tag, actor_country: Some(viewer_tag), war_taxes: Some(snap), ..Default::default() })
                    .unwrap();
                Ok(())
            })
            .unwrap();
            guard.replace(Some(GuiPassGuard::enter(m, None)));
            panels::test_war_taxes_page(panels::HostWindowId::from_addr(node.at()), panels::DisplayedObjectId::from_addr(owner), war_taxes(snap_actor, raised));
        };
        let capture = |key, order: eu4_harmony_core_render::drawing::interaction::BoundAction| Some(buttons::Press::capture(m, key, order.into()).unwrap());
        for mode in ["unchanged", "late", "wrong player", "release", "missing snapshot", "queued"] {
            forget_input();
            set_war_taxes_root(player, player, false);
            let order = war_taxes(player, false);
            let nodes = [button(3, 2), wheel(), button(3, 1), button(4, 1), Object::new(NODE_SIZE).u32(MouseInput::DEVICE, 1).u32(0, 42)];
            let queue = list_of(&nodes);
            let mut pending = Pending::default();
            let destination = |e: Event| if e.kind == 0 { key.clone() } else { mouse.clone() };
            for event in input_events(m, queue.at()).unwrap() {
                if event.button <= 1 {
                    let destination = destination(event);
                    let buttons = destination.buttons(|key| capture(key, order.clone()));
                    let projected = mode != "late";
                    pending.events.insert(event, Reservation { destination, projected, buttons });
                }
            }
            match mode {
                "late" => set_war_taxes_root(player, player, true),
                "wrong player" => set_war_taxes_root(other_player, player, false),
                "missing snapshot" => {
                    guard.take();
                }
                "queued" => {
                    order.clone().enqueue().unwrap();
                }
                _ => {}
            }
            let result = pending.retain(m, queue.at(), None, |event| Ok(Some(destination(event))), false);
            assert!(result.is_ok(), "{mode}: {result:?}");
            assert_eq!(m.ptr(queue.at() + list::HEAD).unwrap(), nodes[0].at());
            assert_eq!(m.ptr(nodes[0].at() + EVENT_NEXT).unwrap(), nodes[1].at());
            if matches!(mode, "unchanged" | "release") {
                assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 5);
                assert!(buttons::native_allowed(m, owner, nodes[2].at()).unwrap());
                // An earlier callback in the same native batch can
                // change a binding after the whole list was admitted.
                set_war_taxes_root(player, player, true);
                assert!(buttons::native_allowed(m, owner + 1, nodes[4].at()).unwrap());
                assert!(!buttons::native_allowed(m, owner, nodes[4].at()).unwrap());
                assert_ne!(m.u16(nodes[4].at() + HANDLED).unwrap(), 0);
                set_war_taxes_root(player, player, false);
                control.set(pointer::STATE, &1i32.to_le_bytes());
                buttons::native_end(m, nodes[2].at()).unwrap();
                batch_end(queue.at());
                if mode == "release" {
                    set_war_taxes_root(player, player, true);
                }
                assert_eq!(buttons::native_allowed(m, owner, nodes[3].at()).unwrap(), mode == "unchanged");
                assert_eq!(m.i32(owner + pointer::STATE).unwrap(), i32::from(mode == "unchanged"));
                buttons::native_end(m, nodes[3].at()).unwrap();
                assert!(native_press(owner, false).is_none());
                set_war_taxes_root(player, player, false);
                let right = [button(3, 2), button(4, 2)];
                let queue = list_of(&right);
                let mut pending = Pending::default();
                let event = input_events(m, queue.at()).unwrap()[0];
                let buttons = mouse.buttons(|key| capture(key, order.clone()));
                pending.events.insert(event, Reservation { destination: mouse.clone(), projected: true, buttons });
                pending.retain(m, queue.at(), None, |_| Ok(Some(mouse.clone())), false).unwrap();
                assert!(buttons::native_allowed(m, owner, right[0].at()).unwrap());
                control.set(pointer::RELEASING, &[1]);
                buttons::native_end(m, right[0].at()).unwrap();
                batch_end(queue.at());
                if mode == "release" {
                    set_war_taxes_root(player, player, true);
                }
                assert_eq!(buttons::native_allowed(m, owner, right[1].at()).unwrap(), mode == "unchanged");
                assert_eq!(m.u8(owner + pointer::RELEASING).unwrap(), u8::from(mode == "unchanged"));
                buttons::native_end(m, right[1].at()).unwrap();
                assert!(native_press(owner, true).is_none());
                // Press on A, reserve the release on B, then have an
                // earlier native callback restore A before dispatch.
                set_war_taxes_root(player, player, false);
                let edges = [button(3, 1), button(4, 1)];
                for (index, edge) in edges.iter().enumerate() {
                    let queue = list_of(std::slice::from_ref(edge));
                    set_war_taxes_root(player, player, index == 1);
                    let event = input_events(m, queue.at()).unwrap()[0];
                    let buttons = mouse.buttons(|key| capture(key, war_taxes(player, index == 1)));
                    let mut pending = Pending::default();
                    pending.events.insert(event, Reservation { destination: mouse.clone(), projected: true, buttons });
                    pending.retain(m, queue.at(), None, |_| Ok(Some(mouse.clone())), false).unwrap();
                    set_war_taxes_root(player, player, false);
                    assert_eq!(buttons::native_allowed(m, owner, edge.at()).unwrap(), index == 0);
                    buttons::native_end(m, edge.at()).unwrap();
                    batch_end(queue.at());
                }
            } else {
                assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 2, "{mode}");
                assert_eq!(m.ptr(queue.at() + list::TAIL).unwrap(), nodes[1].at());
            }
        }
        guard.take();
        forget_input();
    }

    #[test]
    fn a_failed_scene_refresh_retires_the_reserved_nodes_before_reporting_the_error() {
        let _pub_lock = test_publication_lock();
        let image = Image::new();
        image.function(game_heap::DELETE.rva(), release as *const ());
        let m = image.memory();
        let nodes = [button(3, 1), button(1, 0), wheel(), button(3, 2)];
        let queue = list_of(&nodes);
        let mut pending = Pending::default();
        for event in input_events(m, queue.at()).unwrap().into_iter().take(2) {
            pending.events.insert(event, Reservation::new(Destination::Hits(Rc::from([]))));
        }
        let result = pending.check(m, queue.at(), false, || Err("refresh failed".into()));
        assert_eq!(result, Err("refresh failed".into()));
        assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 2);
        assert_eq!(m.ptr(queue.at() + list::HEAD).unwrap(), nodes[1].at());
        assert_eq!(m.ptr(nodes[1].at() + EVENT_NEXT).unwrap(), nodes[3].at());
    }

    #[test]
    fn a_sliding_window_cannot_take_a_map_click_or_another_pages_shortcut() {
        let _pub_lock = test_publication_lock();
        let image = Image::new();
        image.function(game_heap::DELETE.rva(), release as *const ());
        let m = image.memory();
        let key = || Object::new(NODE_SIZE).u32(MouseInput::DEVICE, 1);
        let nodes = [button(3, 1), key(), key()];
        let queue = list_of(&nodes);
        let events = input_events(m, queue.at()).unwrap();
        let mut pending = Pending::default();
        pending.events.insert(events[0], Reservation::new(Destination::Hits(Rc::from([]))));
        pending.events.insert(events[1], Reservation::new(Destination::Hits(Rc::from([Target { owner: 10, node: 1 }]))));
        pending.events.insert(events[2], Reservation::new(Destination::Hits(Rc::from([Target { owner: 11, node: 1 }]))));
        pending
            .retain(
                m,
                queue.at(),
                None,
                |event| {
                    Ok(Some(if event.kind == 0 {
                        Destination::Hits(Rc::from([Target { owner: 11, node: 1 }]))
                    } else {
                        Destination::Hits(Rc::from([Target { owner: 4, node: 3 }]))
                    }))
                },
                false,
            )
            .unwrap();
        assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 1);
        assert_eq!(m.ptr(queue.at() + list::HEAD).unwrap(), nodes[2].at());
    }

    #[test]
    fn losing_a_projected_page_only_retires_its_own_input_events() {
        for lost in [true, false] {
            let _pub_lock = test_publication_lock();
            let image = Image::new();
            image.function(game_heap::DELETE.rva(), release as *const ());
            let m = image.memory();
            let nodes = [button(3, 1), button(1, 0), Object::new(NODE_SIZE).u32(MouseInput::DEVICE, 1), button(4, 1), wheel(), button(3, 2)];
            let queue = list_of(&nodes);
            let target = Target { node: 0, owner: 2 };
            let mut pending = Pending::default();
            for event in input_events(m, queue.at()).unwrap() {
                if event.button != 2 && event.kind != 0 {
                    pending.events.insert(event, Reservation { destination: Destination::Hits(Rc::from([target])), projected: true, buttons: Rc::default() });
                }
            }
            pending.retain(m, queue.at(), None, |_| Ok(Some(Destination::Hits(Rc::from([target])))), lost).unwrap();
            if lost {
                assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 3);
                assert_eq!(m.ptr(queue.at() + list::HEAD).unwrap(), nodes[1].at());
                assert_eq!(m.ptr(nodes[2].at() + EVENT_NEXT).unwrap(), nodes[5].at());
                assert_eq!(m.ptr(nodes[5].at() + PREVIOUS).unwrap(), nodes[2].at());
            } else {
                assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 6);
            }
        }
    }
}
