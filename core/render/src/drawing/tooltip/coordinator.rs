//! The GUI keeps one target identity, one outstanding ticket and its answer.
//! An ordered evaluation can change the world, so a second hit with the same
//! identity must not enqueue it again while it runs or within one projection.
use crate::drawing::{
    panels::{self, DisplayedObjectId, HostWindowId},
    publication::*,
};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HoverTarget {
    pub element: DisplayedObjectId,
    pub host: HostWindowId,
    pub binding: BindingLifetime,
    pub route: HoverRoute,
    pub scope: DemandScope,
    pub hit: HoverHitTarget,
    pub modifiers: HeldModifiers,
}

struct Request {
    target: HoverTarget,
    id: HoverTargetId,
    root: PublicationRoot,
    intent: IntentSerial,
    ticket: Ticket,
    settled: bool,
    displayed: bool,
    answer: Option<HoverRouteOutcome>,
}

struct HoverCoordinator {
    sequence: u64,
    displayed: Option<PublicationRoot>,
    current: Option<Request>,
}

impl HoverCoordinator {
    const fn new() -> Self {
        Self { sequence: 0, displayed: None, current: None }
    }

    fn invalidate(&mut self, executor: &Executor, matches: impl FnOnce(&HoverTarget) -> bool) -> bool {
        if let Some(previous) = self.current.take_if(|r| matches(&r.target)) {
            executor.invalidate_hover(previous.id);
            return true;
        }
        false
    }

    fn note_displayed(&mut self, executor: &Executor, root: PublicationRoot) {
        // A new GUI pass can project different values at the same revision.
        // A pinned answer may have arrived *before* its first matching pass.
        // Let it reach that pass, and never replay an in-flight script.
        if self.current.as_ref().is_some_and(|r| {
            !r.root.same_context(&root) || (r.settled && (r.root.revision < root.revision || (r.root.revision == root.revision && r.displayed)))
        }) {
            self.invalidate(executor, |_| true);
        }
        if self.displayed.is_none_or(|old| !old.same_context(&root) || old.revision < root.revision) {
            self.displayed = Some(root);
        }
    }

    fn resolve(&mut self, executor: &Executor, root: PublicationRoot, target: HoverTarget) -> Option<HoverRouteOutcome> {
        if self.displayed.is_some_and(|shown| shown.same_context(&root) && shown.revision > root.revision) {
            return None;
        }
        if let Some(request) = &mut self.current {
            if request.target == target && request.root.same_context(&root) {
                // The result can arrive before the matching lease is acquired.
                // Never paint it onto another revision or re-submit in flight.
                if request.root.revision == root.revision {
                    // Unhandled delegates to a separate definition demand.
                    // Its same-revision completion must not restart the script.
                    request.displayed |= request.settled && !matches!(request.answer, Some(HoverRouteOutcome::Unhandled));
                    return request.answer.clone();
                }
                if !request.settled || request.root.revision > root.revision {
                    return None;
                }
            }
        }
        self.invalidate(executor, |_| true);
        if panels::GuiInputs::has_pending() {
            return None;
        }
        self.sequence = self.sequence.checked_add(1)?;
        let id = HoverTargetId::new(self.sequence);
        let intent = panels::next_intent_serial();
        let payload = InputPayload::HoverScript(OrderedHoverInput {
            target: id,
            intent,
            binding: target.binding,
            route: target.route,
            hit: target.hit.clone(),
            scope: target.scope.clone(),
            modifiers: target.modifiers,
        });
        let input = OrderedInput::new(panels::next_input_serial(), root.session, root.incarnation, root.viewer_serial, payload);
        // Refusal leaves no ticket. A later GUI turn may try again.
        let ticket = executor.submit(input).ok()?;
        self.current = Some(Request { target, id, root, intent, ticket, settled: false, displayed: false, answer: None });
        None
    }

    fn receive(&mut self, executor: &Executor, event: ResolvedHoverEvent) {
        let Some(request) = self.current.as_mut().filter(|r| r.id == event.target && r.ticket == event.ticket) else { return };
        let Some(active) = executor.active_context() else { return };
        let displayed = self.displayed.filter(|root| root.same_context(&event.root)).map(|root| root.revision);
        if event.root.accepts_pinned_hover(&active, displayed, event.intent, request.intent, event.binding, request.target.binding)
            && event.root.same_context(&request.root)
            && event.root.revision >= request.root.revision
        {
            request.root = event.root;
            request.answer = Some(event.outcome);
            request.settled = true;
        }
    }

    fn settled(&mut self, ticket: Ticket) {
        if let Some(request) = self.current.as_mut().filter(|r| r.ticket == ticket) {
            // ExecutedDisplayDropped also ran the script. A missing answer is
            // terminal for this revision, not permission to replay the input.
            request.settled = true;
        }
    }
}

static COORDINATOR: Mutex<HoverCoordinator> = Mutex::new(HoverCoordinator::new());

fn coordinator() -> std::sync::MutexGuard<'static, HoverCoordinator> {
    COORDINATOR.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn resolve(target: HoverTarget) -> Option<HoverRouteOutcome> {
    let Some(root) = panels::with_active_lease(|lease| lease.root()) else {
        leave_hover();
        return None;
    };
    coordinator().resolve(world_executor(), root, target)
}

pub fn receive_resolved_hover(event: ResolvedHoverEvent) {
    coordinator().receive(world_executor(), event);
}

#[cfg(feature = "dev")]
pub fn hover_is_settled() -> bool {
    let c = coordinator();
    c.current.as_ref().is_none_or(|r| r.settled && c.displayed.is_some_and(|d| d.same_context(&r.root) && d.revision >= r.root.revision))
}

pub fn hover_settled(ticket: Ticket) {
    coordinator().settled(ticket);
}

#[cfg(test)]
pub(in crate::drawing) fn displayed_revision() -> Option<Revision> {
    coordinator().displayed.map(|root| root.revision)
}

pub fn note_gui_displayed_revision(root: PublicationRoot) {
    coordinator().note_displayed(world_executor(), root);
}

pub(super) fn leave_unless(hit: DisplayedObjectId) -> bool {
    coordinator().invalidate(world_executor(), |target| target.element != hit)
}

pub fn invalidate_hover_element(element: DisplayedObjectId) -> bool {
    coordinator().invalidate(world_executor(), |target| element.is_null() || element == target.element)
}

pub fn invalidate_hover_window(host: HostWindowId) -> bool {
    coordinator().invalidate(world_executor(), |target| host == target.host)
}

pub fn leave_hover() -> bool {
    invalidate_hover_element(DisplayedObjectId::NONE)
}

pub(super) fn reset() {
    let mut coord = coordinator();
    coord.invalidate(world_executor(), |_| true);
    coord.displayed = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::objects::campaign::Tag;

    fn target() -> HoverTarget {
        HoverTarget {
            element: DisplayedObjectId::from_addr(101),
            host: HostWindowId::from_addr(202),
            binding: BindingLifetime::new(1),
            route: HoverRoute::CountryView,
            hit: HoverHitTarget::ScriptedControl(ScriptedControlRef { kind: CustomControlKind::Button, name: ContentKey::new("preview").unwrap() }),
            scope: DemandScope::Viewer,
            modifiers: HeldModifiers::default(),
        }
    }

    #[test]
    fn a_hover_waits_for_deferred_player_input_to_take_the_first_free_slot() {
        use eu4_harmony_core_native::memory::Memory;
        let _lock = panels::test_publication_lock();
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        let root = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let mut gui = HoverCoordinator::new();
        let slots = bus.saturate_events();
        let serial = panels::next_input_serial();
        let player = OrderedInput::new(serial, root.session, root.incarnation, root.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(true)));
        assert!(matches!(panels::GuiInputs::batch(root, vec![player]), Ok(panels::Admission::Deferred)));
        bus.release_events(1);
        gui.resolve(bus, root, target());
        assert_eq!(gui.sequence, 0);
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        panels::GuiInputs::retry(&Memory { base: 0 }, 0);
        assert!(!panels::GuiInputs::has_pending());
        assert_eq!(bus.metrics().pending_ordered_inputs, 1);
        bus.release_events(slots - 1);
        gui.resolve(bus, root, target());
        assert!(gui.current.is_some());
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected ordered inputs") };
        assert_eq!(task.inputs[0].serial, serial);
        assert!(matches!(task.inputs[1].payload, InputPayload::HoverScript(_)));
        bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, ..Default::default() });
    }

    #[test]
    fn a_same_revision_projection_retires_a_displayed_hover_but_keeps_the_first_answer() {
        let bus = Executor::new();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        let root = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let mut gui = HoverCoordinator::new();
        gui.resolve(&bus, root, target());
        gui.note_displayed(&bus, root);
        let request = gui.current.as_ref().unwrap();
        let event = ResolvedHoverEvent {
            ticket: request.ticket,
            serial: bus.ticket_status(request.ticket).unwrap().serial,
            target: request.id,
            intent: request.intent,
            binding: request.target.binding,
            root,
            outcome: HoverRouteOutcome::TerminatedClaimedEmpty,
        };
        gui.receive(&bus, event);
        gui.note_displayed(&bus, root);
        assert!(gui.resolve(&bus, root, target()).is_some());
        assert!(gui.resolve(&bus, root, target()).is_some());
        gui.note_displayed(&bus, root);
        assert!(gui.resolve(&bus, root, target()).is_none());
        assert_eq!(gui.sequence, 2);
    }

    #[test]
    fn an_obsolete_answer_cannot_cross_a_binding_modifier_context_or_displayed_revision() {
        let bus = Executor::new();
        let viewer = Viewer::Player(Tag(0x0100_0001_0041_5246));
        bus.install_world(true, SessionId::FIRST, viewer).unwrap();
        let root = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let mut gui = HoverCoordinator::new();
        let mut current = target();
        gui.note_displayed(&bus, root);
        assert!(gui.resolve(&bus, root, current.clone()).is_none());
        let request = gui.current.as_ref().unwrap();
        let answer = ResolvedHoverEvent {
            ticket: request.ticket,
            serial: bus.ticket_status(request.ticket).unwrap().serial,
            target: request.id,
            intent: request.intent,
            binding: current.binding,
            root,
            outcome: HoverRouteOutcome::TerminatedClaimedEmpty,
        };
        for stale in [
            ResolvedHoverEvent { binding: BindingLifetime::new(2), ..answer.clone() },
            ResolvedHoverEvent { root: PublicationRoot { viewer_serial: root.viewer_serial.next(), ..root }, ..answer.clone() },
            ResolvedHoverEvent { intent: IntentSerial::new(answer.intent.get() + 1), ..answer.clone() },
        ] {
            gui.receive(&bus, stale);
            assert!(gui.resolve(&bus, root, current.clone()).is_none());
        }
        let newer = bus.publish_initial(root.revision.next(), |_| Ok(())).unwrap();
        gui.note_displayed(&bus, newer);
        gui.receive(&bus, answer.clone());
        assert!(gui.resolve(&bus, newer, current.clone()).is_none());
        assert_eq!(bus.metrics().pending_ordered_inputs, 1);
        gui.settled(answer.ticket);
        assert!(gui.resolve(&bus, newer, current.clone()).is_none());
        assert_eq!(bus.metrics().pending_ordered_inputs, 2);
        current.binding = BindingLifetime::new(3);
        gui.resolve(&bus, newer, current.clone());
        current.modifiers.shift = true;
        gui.resolve(&bus, newer, current.clone());
        gui.receive(&bus, answer);
        assert!(gui.resolve(&bus, newer, current).is_none());
        assert_eq!(bus.metrics().pending_ordered_inputs, 4);
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected ordered inputs") };
        assert_eq!(task.inputs.iter().map(|i| i.display_obsolete).collect::<Vec<_>>(), [true, true, true, false]);
        bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, ..Default::default() });
    }
}
