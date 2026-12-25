//! A click on a published control carries its original binding until the
//! next exclusive interface pass or ordered simulation handoff. Only an
//! admitted release whose displayed object, host, binding lifetime, scope,
//! visibility, eligibility, and intended change still match may fire.
mod decision;
mod event;
#[cfg(test)]
mod panel_tests;
pub use event::defer_native_pause_removal;
pub(crate) use event::event_retirement_point;
pub(super) use event::{clear_deferred_native_removals, clear_world_event_state, flush_deferred_native_removals, maintain_windows};
pub(super) use event::{is_question_retired, mark_question_retired, release_window_pause_hold, reserve_window_pause_hold, OPTION_INDEX};
mod queue;
mod taxes;
pub(super) mod time;
pub use time::{TimeControl, TimeShortcutRefusal};

use super::panels::{
    self,
    types::{
        world_executor, BindingLifetime, ControlName, CountryPageIndex, DisplayedObjectId, GameText, HostWindowId, PressStamp, ScriptedProvince, SpriteFrame,
    },
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::{campaign::Tag, gui::classes, GuiButton, GuiElement, GuiWindow},
    points::Point,
};

use queue::Target;
pub(super) use queue::{custom_button_order, generation, posted, settled, war_taxes_order};
pub use queue::{war_taxes, BoundAction, Refusal, Status, Ticket};
use std::{cell::RefCell, collections::BTreeMap, sync::Mutex};
pub use taxes::{active_war_taxes_snapshot, play_named_sound_once, play_war_taxes_sound_once, BUTTON_DISABLED};
pub(super) use taxes::{war_binding, war_host_destroyed};

const TEXT_LIMIT: u64 = 64 * 1024;
/// Second shortcut record immediately following `GuiButton::KEY` (16 bytes each).
const SECOND_KEY_STRIDE: usize = 0x10;

/// Scope locked in at button press so release never redirects through a
/// panel's current selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingScope {
    Actor { actor: Tag, sender: Tag },
    Scripted(panels::ScriptedHostScope),
    Navigation { player: Tag, page_index: Option<CountryPageIndex> },
    NativeListener,
}

/// Explicit state transition locked in at button press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntendedChange {
    ToggleWarTaxes { raise: bool },
    ClickCustomButton { button_name: ControlName, target_country: Tag, province: ScriptedProvince },
    Navigate(panels::Intent),
    NativePublished(BoundAction),
}

/// Snapshot of a live native button's binding-sensitive fields captured on
/// press. Detects in-place rebinding at the exact same address even when
/// external receiver pointers stay unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ButtonFingerprint {
    pub class: DisplayedObjectId,
    pub definition: DisplayedObjectId,
    pub provider: DisplayedObjectId,
    pub index: i32,
    pub frame: SpriteFrame,
    pub key: i32,
    pub modifier: i32,
    pub other_key: i32,
    pub other_modifier: i32,
    pub fallback_shortcut: GameText,
}

impl ButtonFingerprint {
    pub fn capture(m: &Memory, owner: DisplayedObjectId) -> Result<Option<Self>> {
        if owner.is_null() {
            return Ok(None);
        }
        let addr = owner.addr();
        let class = m.ptr(addr)?;
        if !panels::mounts_button_shortcut_method(m, owner)? {
            return Ok(None);
        }
        let definition = m.ptr(addr + GuiButton::DEFINITION)?;
        let fallback_shortcut = if definition != 0 && m.u64(definition + GuiButton::SHORTCUT + game_string::SIZE)? <= TEXT_LIMIT {
            GameText::from_bytes(game_string::read(m, definition + GuiButton::SHORTCUT)?).map_err(|_| "invalid button shortcut length")?
        } else {
            GameText::empty()
        };
        Ok(Some(Self {
            class: DisplayedObjectId::from_addr(class),
            definition: DisplayedObjectId::from_addr(definition),
            provider: DisplayedObjectId::from_addr(m.ptr(addr + GuiButton::PROVIDER)?),
            index: m.i32(addr + GuiButton::INDEX)?,
            frame: SpriteFrame::new(m.i32(addr + GuiButton::FRAME)?),
            key: m.i32(addr + GuiButton::KEY)?,
            modifier: m.i32(addr + GuiButton::KEY + GuiButton::MODIFIER)?,
            other_key: m.i32(addr + GuiButton::KEY + SECOND_KEY_STRIDE)?,
            other_modifier: m.i32(addr + GuiButton::KEY + SECOND_KEY_STRIDE + GuiButton::MODIFIER)?,
            fallback_shortcut,
        }))
    }
}

/// Full press-time credential verified again on release, shortcut, and
/// deferred native dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PressCredential {
    pub object: DisplayedObjectId,
    pub host: HostWindowId,
    pub lifetime: BindingLifetime,
    pub scope: BindingScope,
    pub intended: IntendedChange,
    pub press_stamp: Option<PressStamp>,
    pub fingerprint: Option<ButtonFingerprint>,
}

// Native constructors publish their command once. The owner is only a
// lookup key. A destructor running after address reuse must leave the
// replacement's registration intact. No receiver lock crosses a game call.
static RECEIVERS: Mutex<BTreeMap<DisplayedObjectId, BoundAction>> = Mutex::new(BTreeMap::new());

struct Receiver {
    owner: DisplayedObjectId,
    action: BoundAction,
}

/// A panel owns the button until it drops this registration. Replacing a
/// button at the same address creates a fresh lifetime, even for the same order.
#[must_use]
pub struct PublishedReceiver {
    _receiver: Receiver,
}

impl PublishedReceiver {
    pub fn publish(host: HostWindowId, button: DisplayedObjectId, actor: Option<Tag>, command: panels::DomainCommand) -> Option<Self> {
        Self::install(host, button, |binding| Target::Domain { binding, actor, command })
    }

    pub(super) fn local(host: HostWindowId, button: DisplayedObjectId, id: panels::local_actions::LocalAction) -> Option<Self> {
        Self::install(host, button, |binding| Target::LocalGui { binding, id })
    }

    fn install(host: HostWindowId, button: DisplayedObjectId, target: impl FnOnce(Binding) -> Target) -> Option<Self> {
        if !panels::on_gui_thread() || host.is_null() || button.is_null() {
            return None;
        }
        let binding = Binding::new(button, host, panels::ordered_root()?)?;
        let action = BoundAction::new(target(binding));
        let mut receivers = RECEIVERS.lock().unwrap();
        if receivers.len() >= panels::local_actions::MAX_BUTTONS && !receivers.contains_key(&button) {
            return None;
        }
        let old = receivers.insert(button, action.clone());
        drop(receivers);
        if let Some(old) = old {
            world_executor().invalidate_binding(old.lifetime());
        }
        Some(Self { _receiver: Receiver { owner: button, action } })
    }
}

impl Target {
    fn panel_host(&self) -> Option<HostWindowId> {
        match self {
            Self::Domain { binding, .. } | Self::LocalGui { binding, .. } => Some(binding.host),
            _ => None,
        }
    }
}

pub(super) fn panel_button_destroyed(button: DisplayedObjectId) {
    let retired = {
        let mut receivers = RECEIVERS.lock().unwrap();
        if receivers.get(&button).and_then(|order| order.target.panel_host()).is_none() {
            return;
        }
        receivers.remove(&button)
    };
    if let Some(order) = retired {
        world_executor().invalidate_binding(order.lifetime());
    }
}

pub(super) fn reset_panel_receivers() {
    let retired: Vec<_> = RECEIVERS.lock().unwrap().extract_if(.., |_, order| order.target.panel_host().is_some()).collect();
    for (_, order) in retired {
        world_executor().invalidate_binding(order.lifetime());
    }
}

impl Receiver {
    fn publish(owner: DisplayedObjectId, action: BoundAction) -> Self {
        RECEIVERS.lock().unwrap().insert(owner, action.clone());
        Self { owner, action }
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        world_executor().invalidate_binding(self.action.lifetime());
        let mut receivers = RECEIVERS.lock().unwrap();
        if receivers.get(&self.owner) == Some(&self.action) {
            receivers.remove(&self.owner);
        }
    }
}

pub(super) fn published(owner: DisplayedObjectId) -> Option<BoundAction> {
    RECEIVERS.lock().unwrap().get(&owner).cloned()
}

impl BoundAction {
    fn submit_serial(&self, m: &Memory, idler: usize, stamp: Option<PressStamp>, serial: panels::InputSerial) -> std::result::Result<(), Refusal> {
        match self.target {
            Target::WarTaxes { .. } => taxes::submit(m, self, stamp, serial),
            Target::Time { control, .. } => time::click(m, panels::IdlerId::from_addr(idler), control, Some(time::ButtonPress { order: self, stamp }), serial),
            _ => self.enqueue_serial(stamp, serial).map(drop),
        }
    }

    /// The original native signal runs once. On capacity pressure only
    /// its owned order may be retried, never the signal or its siblings.
    pub(super) fn submit_receiver(self, m: &Memory, owner: DisplayedObjectId, stamp: Option<PressStamp>, idler: usize) {
        self.submit_receiver_with_slot(m, owner, stamp, idler, None);
    }

    pub(super) fn submit_receiver_with_slot(self, m: &Memory, owner: DisplayedObjectId, stamp: Option<PressStamp>, idler: usize, province_slot: Option<usize>) {
        let Some(root) = panels::ordered_root() else { return };
        let serial = panels::next_input_serial();
        let retry = self.clone();
        let result = panels::GuiInputs::submit(
            root,
            serial,
            || self.submit_serial(m, idler, stamp, serial),
            move |m, live, serial| {
                if idler != 0 && live == 0 {
                    return Err(Refusal::Full);
                }
                if idler != 0 && live != idler
                    || !retry.accepts_native(retry.current(m, owner.addr()).as_ref())
                    || m.u8(owner.addr() + GuiElement::DEAD) != Ok(0)
                    || (m.ptr(owner.addr()) == Ok(m.at(classes::BUTTON))
                        && (m.u8(owner.addr() + panels::scripted::BUTTON_PROHIBIT_SHOW) != Ok(0)
                            || m.u8(owner.addr() + BUTTON_DISABLED) != Ok(0)
                            || m.i32(owner.addr() + GuiButton::STATE) == Ok(GuiButton::STATE_DISABLED)))
                    || retry.target.binding().is_some_and(|b| m.u8(b.host.addr() + GuiWindow::DEAD) != Ok(0))
                    || province_slot.is_some_and(|slot| m.ptr(slot).unwrap_or(0) == 0)
                {
                    return Err(Refusal::Expired);
                }
                retry.submit_serial(m, idler, stamp, serial)
            },
        );
        if let Err(reason) = result {
            eu4_harmony_core_base::log_once!("drawing: native receiver refused: {reason:?}");
        }
    }

    pub(super) fn current(&self, m: &Memory, owner: usize) -> Option<Self> {
        match &self.target {
            Target::WarTaxes { lifetime, .. } => {
                let snap = active_war_taxes_snapshot().filter(|s| s.eligible && s.actor.normal())?;
                panels::current_page_action(m, DisplayedObjectId::from_addr(owner), *lifetime).filter(|order| *order == war_taxes_order(&snap, *lifetime))
            }
            Target::CustomButton { command, lifetime } => panels::scripted::current_receiver_order(m, DisplayedObjectId::from_addr(owner), *lifetime, command),
            Target::Domain { .. } | Target::LocalGui { .. } | Target::Time { .. } | Target::EventOption { .. } | Target::Decision { .. } => {
                published(DisplayedObjectId::from_addr(owner))
            }
        }
    }
}

impl PressCredential {
    pub fn valid_stamp(&self) -> bool {
        // The executor validates the world epoch. Only the GUI knows whether
        // the button was destroyed or rebound inside that epoch.
        if let IntendedChange::NativePublished(order) = &self.intended {
            if order.target.panel_host().is_some() && RECEIVERS.lock().unwrap().get(&self.object) != Some(order) {
                return false;
            }
        }
        match self.press_stamp {
            Some(stamp) => world_executor().validate_press(stamp, self.lifetime),
            None => world_executor().active_context().is_none(),
        }
    }

    pub fn matches_display(&self) -> bool {
        match &self.intended {
            IntendedChange::ToggleWarTaxes { raise } if !self.lifetime.is_none() => {
                self.fingerprint.as_ref().is_some_and(|fp| fp.frame.raw() == 1 + i32::from(!raise))
            }
            _ => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CurrentBinding {
    pub(super) command: Command,
    pub(super) host: HostWindowId,
    pub(super) lifetime: BindingLifetime,
    pub(super) scope: BindingScope,
    pub(super) intended: IntendedChange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Ready(BoundAction),
    Navigation(panels::Intent),
    Stale,
}

impl Command {
    pub(super) fn navigation(intent: panels::Intent) -> Self {
        Self::Navigation(intent)
    }

    pub(super) fn intent(&self) -> Option<panels::Intent> {
        match self {
            Self::Navigation(intent) => Some(*intent),
            _ => None,
        }
    }
}

/// One credential for local dispatch, shortcuts, deferred input and
/// release across frames. Carries the host, binding lifetime, scope, and
/// intended change captured when resolved so release cannot rebind or redirect.
#[derive(Clone, PartialEq, Eq)]
pub struct Action {
    native_receivers: bool,
    page: Option<panels::Context>,
    value: Command,
    host: HostWindowId,
    lifetime: BindingLifetime,
    scope: BindingScope,
    intended: IntendedChange,
}

impl From<BoundAction> for Action {
    fn from(order: BoundAction) -> Self {
        let (lifetime, scope, intended) = match &order.target {
            Target::WarTaxes { lifetime, actor, raised } => {
                let sender = panels::with_active_lease(|l| l.root().viewer.sender_tag()).unwrap_or(*actor);
                (*lifetime, BindingScope::Actor { actor: *actor, sender }, IntendedChange::ToggleWarTaxes { raise: !*raised })
            }
            Target::CustomButton { command: cmd, lifetime } => (
                *lifetime,
                BindingScope::Scripted(panels::ScriptedHostScope { from: cmd.from, target_country: cmd.target_country, province: cmd.province }),
                IntendedChange::ClickCustomButton { button_name: cmd.button_name.clone(), target_country: cmd.target_country, province: cmd.province },
            ),
            Target::Domain { binding, actor: None, .. } | Target::LocalGui { binding, .. } | Target::Time { binding, .. } => {
                (binding.stamp.binding, BindingScope::NativeListener, IntendedChange::NativePublished(order.clone()))
            }
            Target::Domain { binding, actor: Some(actor), .. } | Target::Decision { binding, actor, .. } | Target::EventOption { binding, actor, .. } => {
                (binding.stamp.binding, BindingScope::Actor { actor: *actor, sender: binding.sender }, IntendedChange::NativePublished(order.clone()))
            }
        };
        let host = order.target.binding().map_or(HostWindowId::NONE, |b| b.host);
        Self { native_receivers: false, page: None, value: Command::Ready(order), host, lifetime, scope, intended }
    }
}

impl Action {
    pub(super) fn page_bound(
        page: panels::Context,
        value: Command,
        host: HostWindowId,
        lifetime: BindingLifetime,
        scope: BindingScope,
        intended: IntendedChange,
    ) -> Self {
        Self { native_receivers: false, page: Some(page), value, host, lifetime, scope, intended }
    }

    pub(super) fn scripted(
        order: BoundAction,
        host: HostWindowId,
        lifetime: BindingLifetime,
        scope: BindingScope,
        intended: IntendedChange,
        native_receivers: bool,
    ) -> Self {
        Self { native_receivers, page: None, value: Command::Ready(order), host, lifetime, scope, intended }
    }

    pub fn resolve(idler: usize, owner: usize) -> Option<Self> {
        panels::resolve(idler, owner).or_else(|| panels::ordered_root().and_then(|_| published(DisplayedObjectId::from_addr(owner))).map(Self::from))
    }

    /// The ordinary input pass may run without a staged country scene.
    /// Recover the host from the GUI-owned page and use this pass's publication.
    pub fn native_war_taxes(m: &Memory, owner: DisplayedObjectId) -> Result<Option<Self>> {
        let Some(host) = panels::economy_war_taxes_button(m, owner)? else { return Ok(None) };
        let Some(snapshot) = active_war_taxes_snapshot().filter(|s| s.eligible && s.actor.normal()) else { return Ok(None) };
        let mut action = Self::from(war_taxes_order(&snapshot, war_binding(host, owner, &snapshot)));
        action.host = host;
        Ok(Some(action))
    }

    pub fn is_local_gui(&self) -> bool {
        matches!(self.receiver_order().map(|order| &order.target), Some(Target::LocalGui { .. }))
    }

    pub fn local(&self) -> bool {
        !self.native_receivers
    }

    /// Keep the press-time order across earlier receivers in the same native signal.
    pub fn receiver_order(&self) -> Option<&BoundAction> {
        match &self.value {
            Command::Ready(order) => Some(order),
            _ => None,
        }
    }

    pub fn host(&self) -> HostWindowId {
        self.host
    }

    pub fn lifetime(&self) -> BindingLifetime {
        self.lifetime
    }

    pub fn scope(&self) -> BindingScope {
        self.scope
    }

    pub fn intended(&self) -> &IntendedChange {
        &self.intended
    }

    /// Captures a complete [`PressCredential`] for `owner` at press time.
    pub fn credential(&self, m: &Memory, owner: DisplayedObjectId) -> Result<PressCredential> {
        Ok(PressCredential {
            object: owner,
            host: self.host,
            lifetime: self.lifetime,
            scope: self.scope,
            intended: self.intended.clone(),
            press_stamp: world_executor().capture_press(self.lifetime),
            fingerprint: ButtonFingerprint::capture(m, owner)?,
        })
    }

    /// Called only during exclusive native dispatch, with a freshly
    /// identified receiver. A held action never supplies a live pointer.
    pub fn still_bound(&self, m: &Memory, owner: usize, credential: &PressCredential) -> Result<bool> {
        let valid = self.matches_binding(m, owner, credential)?;
        #[cfg(feature = "dev")]
        if !valid {
            log!("drawing: rejected stale GUI binding owner={owner:x} expected={:?} lifetime={:?}", self.value, self.lifetime);
        }
        Ok(valid)
    }

    fn matches_binding(&self, m: &Memory, owner: usize, credential: &PressCredential) -> Result<bool> {
        if !credential.valid_stamp()
            || !credential.matches_display()
            || credential.object.addr() != owner
            || credential.host != self.host
            || credential.scope != self.scope
            || credential.lifetime != self.lifetime
            || credential.intended != self.intended
            || ButtonFingerprint::capture(m, credential.object)? != credential.fingerprint
        {
            return Ok(false);
        }
        let now = match (&self.page, &self.value) {
            (Some(page), _) => page.current(m, owner, &self.value)?,
            (None, Command::Ready(order)) if order.is_war_taxes() && !self.host.is_null() => {
                return Ok(Self::native_war_taxes(m, credential.object)?.as_ref() == Some(self) && order.accepts_native(Some(order)));
            }
            (None, Command::Ready(order)) => {
                if let Some(bound) = panels::bound_scripted_control(DisplayedObjectId::from_addr(owner)) {
                    if !bound.visible || !bound.eligible || bound.open_country != self.native_receivers {
                        None
                    } else {
                        order.current(m, owner).map(|cmd| CurrentBinding {
                            command: Command::Ready(cmd),
                            host: bound.host_window,
                            lifetime: bound.lifetime,
                            scope: BindingScope::Scripted(bound.scope),
                            intended: self.intended.clone(),
                        })
                    }
                } else {
                    order.current(m, owner).map(|cmd| CurrentBinding {
                        command: Command::Ready(cmd),
                        host: self.host,
                        lifetime: self.lifetime,
                        scope: self.scope,
                        intended: self.intended.clone(),
                    })
                }
            }
            _ => None,
        };
        Ok(match (&self.value, now) {
            (Command::Navigation(intent), Some(CurrentBinding { command: Command::Navigation(current), host, lifetime, scope, intended })) => {
                *intent == current && host == self.host && lifetime == self.lifetime && scope == self.scope && intended == self.intended
            }
            (Command::Ready(order), Some(CurrentBinding { command: Command::Ready(current), host, lifetime, scope, intended })) => {
                host == self.host && lifetime == self.lifetime && scope == self.scope && intended == self.intended && order.accepts_native(Some(&current))
            }
            _ => false,
        })
    }

    pub fn trace(&self, owner: usize, edge: &str, result: &str) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static TRACES: AtomicU32 = AtomicU32::new(0);
        if !super::interaction::TRACE_BUTTONS || TRACES.fetch_add(1, Ordering::Relaxed) >= 2048 {
            return;
        }
        if let Command::Ready(order) = &self.value {
            log!("drawing: GUI binding {order:?} owner={owner:x} edge={edge} result={result}");
        }
    }

    /// Only a local change in navigation requires a new candidate walk.
    /// Accepted war taxes clicks play the native `war_taxes` sound once on the
    /// GUI if no matching voice is already active.
    pub fn apply(&self, m: &Memory, idler: usize, press_stamp: Option<PressStamp>) -> Result<ApplyOutcome> {
        self.apply_serial(m, idler, press_stamp, panels::next_input_serial())
    }

    pub fn apply_serial(&self, m: &Memory, idler: usize, press_stamp: Option<PressStamp>, serial: panels::InputSerial) -> Result<ApplyOutcome> {
        if self.native_receivers {
            return Err("shield requires native receiver dispatch".into());
        }
        if let Command::Navigation(intent) = self.value {
            panels::apply(m, idler, intent)?;
            return Ok(ApplyOutcome::Rebuild);
        }
        let Command::Ready(order) = &self.value else { return Ok(ApplyOutcome::Handled) };
        if let Target::LocalGui { id, .. } = order.target {
            if !press_stamp.is_some_and(|stamp| world_executor().validate_press(stamp, self.lifetime)) || !order.accepts_native(Some(order)) {
                return Ok(ApplyOutcome::Handled);
            }
            return panels::local_actions::invoke(id, m, panels::IdlerId::from_addr(idler));
        }
        let result = order.submit_serial(m, idler, press_stamp, serial);
        if result.is_ok() {
            order.remember_application(serial);
        }
        Ok(if result == Err(Refusal::Full) { ApplyOutcome::Full } else { ApplyOutcome::Handled })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyOutcome {
    Handled,
    Rebuild,
    Full,
}

#[test]
fn single_use_targets_stay_claimed_while_their_tickets_are_pending() {
    use super::publication::{DecisionSeed, EventNumber, EventOptionIndex, QuestionId, SessionId, Viewer};
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    let actor = Tag(0x0100_0001_0041_5246);
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
    let binding = |id| Binding::new(DisplayedObjectId::from_addr(id), HostWindowId::from_addr(1), root).unwrap();
    let decision = BoundAction::new(Target::Decision { binding: binding(2), actor, decision_name: "test".into(), seed: DecisionSeed(2) });
    let _decision = Receiver::publish(DisplayedObjectId::from_addr(2), decision.clone());
    let window_lifetime = bus.next_binding_lifetime();
    let option = |index| {
        BoundAction::new(Target::EventOption {
            binding: binding(3 + index as usize),
            actor,
            window_lifetime,
            pending_id: QuestionId::new(7),
            event_id: EventNumber(42),
            seed: 1,
            option: EventOptionIndex(index),
        })
    };
    let first = option(0);
    let second = option(1);
    let _first = Receiver::publish(DisplayedObjectId::from_addr(3), first.clone());
    let _second = Receiver::publish(DisplayedObjectId::from_addr(4), second.clone());
    let taxes = war_taxes(actor, false);
    for (order, duplicate) in [(&first, &second), (&decision, &decision), (&taxes, &taxes)] {
        order.enqueue().unwrap();
        assert_eq!(duplicate.enqueue(), Err(Refusal::Duplicate));
    }
    assert_eq!(bus.pending_input_count(), 3);
}

#[test]
fn repeated_domain_clicks_share_a_binding_but_dispatch_each_serial_in_order() {
    use super::publication::{DomainCommand, InputPayload, OrderedCommand, SessionId, SimulationCompletion, SimulationWork, Viewer};
    use eu4_harmony_core_world::domain::development;
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    let actor = Tag(0x0100_0001_0041_5246);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
    let button = DisplayedObjectId::from_addr(5);
    let command = DomainCommand::Development(development::Command::Written(GameText::from_bytes(b"test={ }").unwrap()));
    let _receiver = PublishedReceiver::publish(HostWindowId::from_addr(1), button, Some(actor), command.clone()).unwrap();
    let order = published(button).unwrap();
    let mut clicks = Vec::new();
    for _ in 0..10 {
        assert!(order.accepts_native(Some(&order)));
        let serial = panels::next_input_serial();
        let stamp = bus.capture_press(order.lifetime());
        let Ticket::Ordered(ticket) = order.enqueue_serial(stamp, serial).unwrap();
        assert_eq!(order.enqueue_serial(stamp, serial), Err(Refusal::Duplicate));
        clicks.push((serial, ticket));
    }
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert!(batch.inputs.iter().map(|input| (input.serial, input.ticket)).eq(clicks));
    for input in &batch.inputs {
        assert_eq!(
            input.payload,
            InputPayload::Command { binding: order.lifetime(), command: OrderedCommand::Domain { actor: Some(actor), command: command.clone() } }
        );
    }
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
}

pub(super) fn points() -> Vec<Point> {
    let mut points = event::points();
    points.extend(decision::points());
    points.extend(taxes::points());
    points.extend(time::points());
    points
}

pub(super) fn reset() {
    queue::reset();
    taxes::reset();
    time::reset();
    event::reset();
    decision::reset();
    panels::on_world_reset();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Binding {
    owner: DisplayedObjectId,
    host: HostWindowId,
    sender: Tag,
    stamp: PressStamp,
}

impl Binding {
    fn new(owner: DisplayedObjectId, host: HostWindowId, root: panels::PublicationRoot) -> Option<Self> {
        let bus = world_executor();
        let stamp = bus.capture_press(bus.next_binding_lifetime())?;
        if stamp.session != root.session || stamp.incarnation != root.incarnation || stamp.viewer_serial != root.viewer_serial {
            return None;
        }
        Some(Self { owner, host, sender: root.viewer.sender_tag(), stamp })
    }
}

#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn test_decision_binding(row: HostWindowId, owner: DisplayedObjectId) -> impl Drop {
    let root = panels::ordered_root().unwrap();
    let binding = Binding::new(owner, row, root).unwrap();
    let order = BoundAction::new(Target::Decision {
        binding,
        actor: root.viewer.seen_as(),
        decision_name: "decision".into(),
        seed: eu4_harmony_core_world::commands::DecisionSeed(42),
    });
    Receiver::publish(owner, order)
}

pub(super) struct Admission {
    pub(super) order: BoundAction,
    pub(super) credential: PressCredential,
}

pub(super) enum ReceiverState {
    Standalone,
    Admitted(Box<Admission>),
    Consumed,
}

thread_local! {
    static ADMITTED:RefCell<ReceiverState>=const{RefCell::new(ReceiverState::Standalone)};
}

/// Keep the press visible for the entire native signal, even if an
/// earlier receiver destroys the row or rebuilds the options.
pub fn with_admitted_receiver<R>(order: BoundAction, credential: PressCredential, run: impl FnOnce() -> R) -> R {
    struct Restore(ReceiverState);
    impl Drop for Restore {
        fn drop(&mut self) {
            ADMITTED.replace(std::mem::replace(&mut self.0, ReceiverState::Standalone));
        }
    }
    let _restore = Restore(ADMITTED.replace(ReceiverState::Admitted(Box::new(Admission { order, credential }))));
    run()
}

// Consume repeated or mismatched receiver invocations without looking up a new binding.
pub(super) fn admitted_signal(matches: impl FnOnce(&BoundAction, &PressCredential) -> bool) -> ReceiverState {
    ADMITTED.with_borrow_mut(|slot| match slot {
        ReceiverState::Standalone => ReceiverState::Standalone,
        ReceiverState::Admitted(a) if matches(&a.order, &a.credential) => std::mem::replace(slot, ReceiverState::Consumed),
        _ => ReceiverState::Consumed,
    })
}

fn choice(host: HostWindowId, button: Option<DisplayedObjectId>, lookup: impl FnOnce() -> Option<BoundAction>) -> bool {
    // A retired binding can outlive its world during teardown. It must
    // still consume stale signals, even though no new order can be sent.
    if !panels::ordered_mode() {
        return false;
    }
    let admitted = admitted_signal(|order, credential| {
        credential.host == host
            && button.is_none_or(|owner| owner == credential.object)
            && matches!((&order.target, button), (Target::Decision { .. }, None) | (Target::EventOption { .. }, Some(_)))
    });
    let ready = || panels::on_gui_thread() && panels::ordered_root().is_some();
    let Admission { order, credential } = match admitted {
        ReceiverState::Consumed => return true,
        ReceiverState::Admitted(press) if ready() => *press,
        ReceiverState::Admitted(_) => return true,
        // Only DISPATCH can attest to the binding at press time.
        ReceiverState::Standalone => return lookup().is_some(),
    };
    let m = hooked_memory();
    if published(credential.object).as_ref() == Some(&order)
        && Action::from(order.clone()).still_bound(&m, credential.object.addr(), &credential).unwrap_or(false)
    {
        order.submit_receiver(&m, credential.object, credential.press_stamp, 0);
    }
    true
}

/// Consume only the original admission. Neither a second signal nor a
/// replacement at the same address can turn into a new click.
pub fn consume_admitted_domain(host: HostWindowId, button: DisplayedObjectId) -> bool {
    consume_panel(host, button, &hooked_memory())
}

fn consume_panel(host: HostWindowId, button: DisplayedObjectId, m: &Memory) -> bool {
    if !panels::ordered_mode() || !panels::on_gui_thread() {
        return false;
    }
    let admitted = admitted_signal(|order, c| order.target.panel_host() == Some(host) && c.host == host && c.object == button);
    let press = match admitted {
        ReceiverState::Standalone => return published(button).is_some_and(|order| order.target.panel_host() == Some(host)),
        ReceiverState::Consumed => return true,
        ReceiverState::Admitted(press) => press,
    };
    let Admission { order, credential } = *press;
    if panels::ordered_root().is_none() || published(button).as_ref() != Some(&order) {
        return true;
    }
    let action = Action::from(order.clone());
    if action.still_bound(m, button.addr(), &credential) == Ok(true) {
        if action.is_local_gui() {
            if let Err(error) = action.apply(m, panels::gui_idler_addr(), credential.press_stamp) {
                eu4_harmony_core_base::log_once!("drawing: local button failed: {error}");
            }
        } else {
            order.submit_receiver(m, button, credential.press_stamp, 0);
        }
    }
    true
}

pub(super) fn panel_signal(button: DisplayedObjectId) -> bool {
    if !panels::on_gui_thread() || !panels::ordered_mode() {
        return false;
    }
    let admitted = ADMITTED.with_borrow(|state| match state {
        ReceiverState::Admitted(press) if press.credential.object == button => press.order.target.panel_host(),
        _ => None,
    });
    let host = admitted.or_else(|| RECEIVERS.lock().unwrap().get(&button)?.target.panel_host());
    host.is_some_and(|host| consume_admitted_domain(host, button))
}

fn take_decision(row: HostWindowId) -> bool {
    choice(row, None, || decision::lookup(row))
}
fn answer(window: HostWindowId, button: DisplayedObjectId) -> bool {
    choice(window, Some(button), || event::lookup(window, button))
}

#[test]
fn nested_receivers_restore_the_outer_press_and_consume_each_once() {
    let order = war_taxes(Tag(1), false);
    let credential = PressCredential {
        object: DisplayedObjectId::from_addr(7),
        host: HostWindowId::from_addr(8),
        lifetime: BindingLifetime::NONE,
        scope: BindingScope::Actor { actor: Tag(1), sender: Tag(1) },
        intended: IntendedChange::ToggleWarTaxes { raise: true },
        press_stamp: None,
        fingerprint: None,
    };
    let take = |owner| admitted_signal(|_, c| c.object.addr() == owner);
    assert!(matches!(take(7), ReceiverState::Standalone));
    with_admitted_receiver(order.clone(), credential.clone(), || {
        let mut nested = credential;
        nested.object = DisplayedObjectId::from_addr(9);
        with_admitted_receiver(order, nested, || {
            assert!(matches!(take(7), ReceiverState::Consumed));
            assert!(matches!(take(9), ReceiverState::Admitted(_)));
            assert!(matches!(take(9), ReceiverState::Consumed));
        });
        assert!(matches!(take(7), ReceiverState::Admitted(_)));
        assert!(matches!(take(7), ReceiverState::Consumed));
    });
    assert!(matches!(take(7), ReceiverState::Standalone));
}
