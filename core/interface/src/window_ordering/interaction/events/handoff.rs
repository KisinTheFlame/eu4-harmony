//! Keep a native event on the control the player actually saw. A
//! page can fail to open during replay or still be sliding into position.
//! Nested native list changes and unknown event sources remain native.
mod row;
use super::{buttons, list, mouse, native, remove, Scene, EVENT_NEXT, HANDLED, MAX_EVENTS, PREVIOUS, REMOVED};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::text_renderer::OWNER, InGameIdler},
};
use eu4_harmony_core_render::drawing::panels;
pub(super) use row::points;
use row::Row;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    node: usize,
    owner: usize,
}

impl Target {
    fn projected(self, m: &Memory) -> Result<bool> {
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
    Mouse(Rc<[Target]>),
    Shortcut(Option<usize>),
}

impl Destination {
    fn buttons(&self, mut resolve: impl FnMut(usize) -> Option<buttons::Press>) -> Rc<[buttons::Press]> {
        match self {
            Self::Mouse(hits) => hits.iter().filter_map(|hit| resolve(hit.owner)).collect(),
            Self::Shortcut(owner) => owner.iter().copied().filter_map(resolve).collect(),
            Self::Retired => Rc::default(),
        }
    }

    fn row(&self, m: &Memory) -> Result<Row> {
        match self {
            Self::Retired => Ok(Row::Unknown),
            Self::Mouse(hits) => {
                for &hit in hits.iter() {
                    let row = Row::read(m, hit)?;
                    if row != Row::Outside {
                        return Ok(row);
                    }
                }
                Ok(Row::Outside)
            }
            Self::Shortcut(Some(owner)) => Row::read(m, Target { node: m.ptr(owner + native::BUTTON_NODE)?, owner: *owner }),
            Self::Shortcut(None) => Ok(Row::Outside),
        }
    }

    fn projected(&self, m: &Memory) -> Result<bool> {
        match self {
            Self::Retired => Ok(true),
            Self::Mouse(hits) => {
                for hit in hits.iter() {
                    if hit.projected(m)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Self::Shortcut(Some(owner)) => {
                let node = m.ptr(owner + native::BUTTON_NODE)?;
                Target { node, owner: *owner }.projected(m)
            }
            Self::Shortcut(None) => Ok(false),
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
    Ok(Destination::Mouse(hits.into()))
}
#[derive(Clone, Copy, Eq, PartialEq, Hash)]
struct Event {
    node: usize,
    kind: u32,
    button: u32,
}

// Collect first, before removing anything. A key is never a source of
// pointers: the idler's current list must supply every node we touch.
fn input_events(m: &Memory, queue: usize) -> Result<Vec<Event>> {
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
        if m.u32(node + mouse::DEVICE)? == mouse::MOUSE && m.u16(node + HANDLED)? == 0 {
            let kind = m.u32(node + mouse::KIND)?;
            let button = m.u32(node + mouse::BUTTON)?;
            if matches!(kind, 3..=5) && matches!(button, 1 | 2 | 4) {
                events.push(Event { node, kind, button });
            }
        }
        if m.u32(node + mouse::DEVICE)? == 1 && m.u16(node + HANDLED)? == 0 {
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
    projected: Option<Row>,
    buttons: Rc<[buttons::Press]>,
}

impl Reservation {
    fn new(destination: Destination) -> Self {
        Self { destination, projected: None, buttons: Rc::default() }
    }

    fn valid(&self, m: &Memory, event: Event, lost_navigation: bool) -> Result<bool> {
        if let Some(row) = self.projected {
            if lost_navigation || (event.button != 4 && (row == Row::Unknown || row != self.destination.row(m)?)) {
                return Ok(false);
            }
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
    presses: HashMap<usize, Rc<[buttons::Press]>>,
    held: Option<Rc<[buttons::Press]>>,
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
            n.presses = HashMap::new();
        }
    })
}

pub(in super::super) fn native_edge(node: usize, kind: u32) {
    NATIVE.with_borrow_mut(|n| {
        n.held = if kind == mouse::PRESSED { n.presses.remove(&node) } else { None };
    })
}

pub(in super::super) fn native_press(owner: usize) -> Option<buttons::Press> {
    NATIVE.with_borrow(|n| n.held.as_ref()?.iter().find(|p| p.key == owner).cloned())
}

fn cancel(m: &Memory, scene: Option<&Scene>) -> Result<()> {
    let native = NATIVE.with_borrow_mut(|n| n.held.take());
    buttons::cancel(m, scene, native.as_deref().unwrap_or_default())
}

pub fn reserve_input(m: &Memory, idler: usize, retired: bool) -> Result<()> {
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
    let resolve = |owner| buttons::Press::resolve(idler, owner);
    let mut mouse_buttons = None;
    for &event in events {
        let destination = if event.kind == 0 { Destination::Shortcut(buttons::shortcut_owner(m, &scene, event.node)?) } else { mouse.clone() };
        let buttons = match event.button {
            0 => destination.buttons(resolve),
            1 => mouse_buttons.get_or_insert_with(|| mouse.buttons(resolve)).clone(),
            _ => Rc::default(),
        };
        // A native page can also have an independent binding. Leave all
        // other input on that page entirely in the game's hands.
        if !projected && buttons.is_empty() {
            continue;
        }
        let on_page = if event.kind == 0 { projected && destination.projected(m)? } else { mouse_projected };
        let row = on_page.then(|| if event.button == 4 { Row::Outside } else { destination.row(m).unwrap_or(Row::Unknown) });
        PENDING.with_borrow_mut(|pending| {
            if pending.idler != idler {
                *pending = Pending { idler, ..Default::default() };
            }
            // Never let a new cursor retarget an earlier click.
            if pending.events.len() < MAX_EVENTS {
                pending.events.entry(event).or_insert(Reservation { destination, projected: row, buttons });
            }
        });
    }
    Ok(true)
}

pub fn recheck_input(m: &Memory, idler: usize, lost_navigation: bool) -> Result<()> {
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
        let prepared = prepare();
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
                    Ok(Some(Destination::Shortcut(buttons::shortcut_owner(m, scene, event.node)?)))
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
        let mut presses = HashMap::new();
        for event in input_events(m, queue)? {
            let Some(expected) = self.events.get(&event) else { continue };
            let valid = current(event).and_then(|now| {
                if now.as_ref() != Some(&expected.destination) {
                    return Ok(false);
                }
                expected.valid(m, event, lost_navigation)
            });
            if valid == Ok(true) {
                if event.kind == mouse::PRESSED && event.button == 1 && !expected.buttons.is_empty() {
                    presses.insert(event.node, expected.buttons.clone());
                }
            } else {
                if let Err(reason) = valid {
                    error = Some(reason)
                }
                remove(m, queue, event.node)?;
                if event.button == 1 && event.kind == 4 {
                    if let Err(reason) = cancel(m, scene) {
                        error = Some(reason)
                    }
                }
            }
        }
        NATIVE.with_borrow_mut(|n| {
            n.queue = queue;
            n.presses = presses;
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
            campaign::{
                globals::{COUNTRY_MANAGER, WORLD},
                Tag,
            },
            gui::classes,
            Country, CountryManager, World,
        },
        test_image::{Image, Object},
    };
    use eu4_harmony_core_render::drawing::interaction::war_taxes;

    #[test]
    fn a_native_click_and_shortcut_keep_the_original_order_across_replay_and_release() {
        let image = Image::new();
        image.function(game_heap::DELETE.rva(), release as *const ());
        let m = image.memory();
        let player = Tag(0x0100_0001_0041_5246);
        let country = Object::new(Country::WAR_TAXES + 1).u64(Country::TAG, player.0);
        let manager = Object::new(CountryManager::COUNT + 4).vector(CountryManager::LIST, &[0, country.at() as u64]).i32(CountryManager::COUNT, 2);
        let world = Object::new(World::CLEARING + 1).u64(World::PLAYER, player.0);
        image.u64(WORLD, world.at() as u64).u64(COUNTRY_MANAGER, manager.at() as u64);
        let control = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64);
        let owner = control.at();
        let node = Object::new(0x120).u64(OWNER, owner as u64);
        control.set(native::BUTTON_NODE, &node.at().to_le_bytes());
        let mouse = Destination::Mouse(Rc::from([Target { owner, node: node.at() }]));
        let key = Destination::Shortcut(Some(owner));
        let order = war_taxes(player, false);
        for mode in ["unchanged", "late", "wrong player", "release", "invalid", "queued"] {
            forget_input();
            world.set(World::PLAYER, &player.0.to_le_bytes());
            country.set(Country::WAR_TAXES, &[0]);
            let nodes = [button(3, 2), wheel(), button(3, 1), button(4, 1), Object::new(NODE_SIZE).u32(mouse::DEVICE, 1)];
            let queue = list_of(&nodes);
            let mut pending = Pending::default();
            let destination = |e: Event| if e.kind == 0 { key.clone() } else { mouse.clone() };
            for event in input_events(m, queue.at()).unwrap() {
                if event.button <= 1 {
                    let destination = destination(event);
                    let buttons = destination.buttons(|key| Some(buttons::Press::order(key, order)));
                    let projected = (mode != "late").then(|| destination.row(m).unwrap());
                    pending.events.insert(event, Reservation { destination, projected, buttons });
                }
            }
            match mode {
                "late" => country.set(Country::WAR_TAXES, &[1]),
                "wrong player" => world.set(World::PLAYER, &0u64.to_le_bytes()),
                "invalid" => country.set(Country::TAG, &0u64.to_le_bytes()),
                "queued" => {
                    country.set(Country::TAG, &player.0.to_le_bytes());
                    order.enqueue().unwrap();
                }
                _ => {}
            }
            let result = pending.retain(m, queue.at(), None, |event| Ok(Some(destination(event))), false);
            assert_eq!(result.is_err(), mode == "invalid");
            assert_eq!(m.ptr(queue.at() + list::HEAD).unwrap(), nodes[0].at());
            assert_eq!(m.ptr(nodes[0].at() + EVENT_NEXT).unwrap(), nodes[1].at());
            if matches!(mode, "unchanged" | "release") {
                assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 5);
                buttons::native_handler(m, owner, nodes[2].at()).unwrap();
                control.set(pointer::STATE, &1i32.to_le_bytes());
                buttons::native_end(m, nodes[2].at()).unwrap();
                batch_end(queue.at());
                if mode == "release" {
                    country.set(Country::WAR_TAXES, &[1]);
                }
                buttons::native_handler(m, owner, nodes[3].at()).unwrap();
                assert_eq!(m.i32(owner + pointer::STATE).unwrap(), i32::from(mode == "unchanged"));
                buttons::native_end(m, nodes[3].at()).unwrap();
                assert!(native_press(owner).is_none());
            } else {
                assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 2, "{mode}");
                assert_eq!(m.ptr(queue.at() + list::TAIL).unwrap(), nodes[1].at());
            }
        }
    }

    #[test]
    fn a_failed_scene_refresh_retires_the_reserved_nodes_before_reporting_the_error() {
        let image = Image::new();
        image.function(game_heap::DELETE.rva(), release as *const ());
        let m = image.memory();
        let nodes = [button(3, 1), button(1, 0), wheel(), button(3, 2)];
        let queue = list_of(&nodes);
        let mut pending = Pending::default();
        for event in input_events(m, queue.at()).unwrap().into_iter().take(2) {
            pending.events.insert(event, Reservation::new(Destination::Mouse(Rc::from([]))));
        }
        let result = pending.check(m, queue.at(), false, || Err("refresh failed".into()));
        assert_eq!(result, Err("refresh failed".into()));
        assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 2);
        assert_eq!(m.ptr(queue.at() + list::HEAD).unwrap(), nodes[1].at());
        assert_eq!(m.ptr(nodes[1].at() + EVENT_NEXT).unwrap(), nodes[3].at());
    }

    #[test]
    fn a_sliding_window_cannot_take_a_map_click_or_another_pages_shortcut() {
        let image = Image::new();
        image.function(game_heap::DELETE.rva(), release as *const ());
        let m = image.memory();
        let key = || Object::new(NODE_SIZE).u32(mouse::DEVICE, 1);
        let nodes = [button(3, 1), key(), key()];
        let queue = list_of(&nodes);
        let events = input_events(m, queue.at()).unwrap();
        let mut pending = Pending::default();
        pending.events.insert(events[0], Reservation::new(Destination::Mouse(Rc::from([]))));
        pending.events.insert(events[1], Reservation::new(Destination::Shortcut(Some(10))));
        pending.events.insert(events[2], Reservation::new(Destination::Shortcut(Some(11))));
        pending
            .retain(
                m,
                queue.at(),
                None,
                |event| Ok(Some(if event.kind == 0 { Destination::Shortcut(Some(11)) } else { Destination::Mouse(Rc::from([Target { owner: 4, node: 3 }])) })),
                false,
            )
            .unwrap();
        assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 1);
        assert_eq!(m.ptr(queue.at() + list::HEAD).unwrap(), nodes[2].at());
    }

    #[test]
    fn losing_a_projected_page_only_retires_its_own_input_events() {
        for lost in [true, false] {
            let image = Image::new();
            image.function(game_heap::DELETE.rva(), release as *const ());
            let m = image.memory();
            let nodes = [button(3, 1), button(1, 0), Object::new(NODE_SIZE).u32(mouse::DEVICE, 1), button(4, 1), wheel(), button(3, 2)];
            let queue = list_of(&nodes);
            let target = Target { node: 0, owner: 2 };
            let mut pending = Pending::default();
            for event in input_events(m, queue.at()).unwrap() {
                if event.button != 2 && event.kind != 0 {
                    pending.events.insert(
                        event,
                        Reservation { destination: Destination::Mouse(Rc::from([target])), projected: Some(Row::Outside), buttons: Rc::default() },
                    );
                }
            }
            pending.retain(m, queue.at(), None, |_| Ok(Some(Destination::Mouse(Rc::from([target])))), lost).unwrap();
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
