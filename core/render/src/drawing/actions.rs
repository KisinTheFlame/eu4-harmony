//! A click on a published control carries its original binding until the
//! next exclusive interface pass or ordered simulation handoff. Only an
//! admitted release whose displayed object, host, binding lifetime, scope,
//! visibility, eligibility, and intended change still match may fire.
mod decision;
mod event;
pub(crate) use event::event_retirement_point;
mod queue;
mod taxes;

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
    objects::{campaign::Tag, gui::button},
    points::Point,
};
use queue::Target;
pub(super) use queue::{custom_button_order, generation, replay, settled, war_taxes_order};
pub use queue::{war_taxes, BoundAction, Refusal, Status, Ticket};
use std::{cell::RefCell, collections::BTreeMap, sync::Mutex};
pub use taxes::{active_war_taxes_snapshot, play_war_taxes_sound_once, with_admitted_war_taxes, BUTTON_DISABLED};
pub(super) use taxes::{war_binding, war_host_destroyed};

const TEXT_LIMIT: u64 = 64 * 1024;
/// Second shortcut record immediately following `button::KEY` (16 bytes each).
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
        let definition = m.ptr(addr + button::DEFINITION)?;
        let fallback_shortcut = if definition != 0 && m.u64(definition + button::SHORTCUT + game_string::SIZE)? <= TEXT_LIMIT {
            GameText::from_bytes(game_string::read(m, definition + button::SHORTCUT)?).map_err(|_| "invalid button shortcut length")?
        } else {
            GameText::empty()
        };
        Ok(Some(Self {
            class: DisplayedObjectId::from_addr(class),
            definition: DisplayedObjectId::from_addr(definition),
            provider: DisplayedObjectId::from_addr(m.ptr(addr + button::PROVIDER)?),
            index: m.i32(addr + button::INDEX)?,
            frame: SpriteFrame::new(m.i32(addr + button::FRAME)?),
            key: m.i32(addr + button::KEY)?,
            modifier: m.i32(addr + button::KEY + button::MODIFIER)?,
            other_key: m.i32(addr + button::KEY + SECOND_KEY_STRIDE)?,
            other_modifier: m.i32(addr + button::KEY + SECOND_KEY_STRIDE + button::MODIFIER)?,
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
static RECEIVERS: Mutex<BTreeMap<usize, BoundAction>> = Mutex::new(BTreeMap::new());

struct Receiver {
    owner: usize,
    action: BoundAction,
}

impl Receiver {
    fn publish(owner: usize, order: queue::Order) -> Self {
        let action = queue::bind(order);
        RECEIVERS.lock().unwrap().insert(owner, action.clone());
        Self { owner, action }
    }

    fn current(&self) -> bool {
        published(self.owner).as_ref() == Some(&self.action)
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        let mut receivers = RECEIVERS.lock().unwrap();
        if receivers.get(&self.owner) == Some(&self.action) {
            receivers.remove(&self.owner);
        }
    }
}

pub(super) fn published(owner: usize) -> Option<BoundAction> {
    RECEIVERS.lock().unwrap().get(&owner).cloned()
}

impl BoundAction {
    pub(super) fn current(&self, owner: usize) -> Option<Self> {
        match &self.target {
            Target::WarTaxes { lifetime, .. } => active_war_taxes_snapshot().filter(|s| s.eligible && s.actor.normal()).map(|s| war_taxes_order(&s, *lifetime)),
            Target::CustomButton { command, lifetime } => {
                let bound = panels::bound_scripted_control(DisplayedObjectId::from_addr(owner))?;
                if !bound.visible || !bound.eligible || bound.lifetime != *lifetime || bound.click.as_ref() != Some(command) {
                    return None;
                }
                Some(self.clone())
            }
            Target::Native(_) => published(owner),
        }
    }
}

impl PressCredential {
    pub fn valid_stamp(&self) -> bool {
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
    Stale,
}

impl Command {
    pub(super) fn navigation(intent: panels::Intent) -> Self {
        Self::Ready(queue::bind(queue::Order::Navigate(intent)))
    }

    pub(super) fn intent(&self) -> Option<panels::Intent> {
        match self {
            Self::Ready(BoundAction { target: Target::Native(queue::Order::Navigate(intent)), .. }) => Some(*intent),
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
            Target::Native(queue::Order::Navigate(intent)) => (BindingLifetime::NONE, BindingScope::NativeListener, IntendedChange::Navigate(*intent)),
            Target::Native(_) => (BindingLifetime::NONE, BindingScope::NativeListener, IntendedChange::NativePublished(order.clone())),
        };
        Self { native_receivers: false, page: None, value: Command::Ready(order), host: HostWindowId::NONE, lifetime, scope, intended }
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
        panels::resolve(idler, owner).or_else(|| published(owner).map(Self::from))
    }

    /// The ordinary input pass may run without a staged country scene.
    /// Recover the host from the GUI-owned page and use this pass's publication.
    pub fn native_war_taxes(m: &Memory, owner: DisplayedObjectId) -> Result<Option<Self>> {
        let Some(host) = panels::economy_war_taxes_button(m, owner)? else { return Ok(None) };
        let Some(snapshot) = active_war_taxes_snapshot().filter(|s| s.eligible && s.actor.normal()) else { return Ok(None) };
        let mut action = Self::from(war_taxes_order(&snapshot, war_binding(host, &snapshot)));
        action.host = host;
        Ok(Some(action))
    }

    pub fn local(&self) -> bool {
        !self.native_receivers
    }

    /// Keep the press-time order across earlier receivers in the same native signal.
    pub fn scripted_order(&self) -> Option<&BoundAction> {
        match &self.value {
            Command::Ready(order) if order.custom_button_command().is_some() => Some(order),
            _ => None,
        }
    }

    pub fn war_taxes_order(&self) -> Option<&BoundAction> {
        match &self.value {
            Command::Ready(order) if order.is_war_taxes() => Some(order),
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
                        order.current(owner).map(|cmd| CurrentBinding {
                            command: Command::Ready(cmd),
                            host: bound.host_window,
                            lifetime: bound.lifetime,
                            scope: BindingScope::Scripted(bound.scope),
                            intended: self.intended.clone(),
                        })
                    }
                } else {
                    order.current(owner).map(|cmd| CurrentBinding {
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
    pub fn apply(&self, m: &Memory, idler: usize, press_stamp: Option<PressStamp>) -> Result<bool> {
        match &self.value {
            _ if self.native_receivers => Err("shield requires native receiver dispatch".into()),
            Command::Stale => Ok(false),
            Command::Ready(order) => {
                if let Some(intent) = self.value.intent() {
                    panels::apply(m, idler, intent, order.clone())?;
                    return Ok(true);
                }
                if order.is_war_taxes() {
                    taxes::submit(m, order, press_stamp);
                } else {
                    let _ = order.enqueue_with_press(press_stamp);
                }
                Ok(false)
            }
        }
    }
}

pub(super) fn points() -> Vec<Point> {
    let mut points = event::points();
    points.extend(decision::points());
    points.extend(taxes::points());
    points
}

pub(super) fn reset() {
    queue::reset();
    taxes::reset();
    event::reset();
    decision::reset();
    panels::on_world_reset();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Binding(u64);

impl Binding {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Question(usize),
    Decision(usize),
}

thread_local! {
    static SENDING: RefCell<Vec<Source>> = const { RefCell::new(Vec::new()) };
}

fn take_decision(row: usize) -> bool {
    super::on_main() && submit(Source::Decision(row), || decision::lookup(row), |order| order.submit(&hooked_memory()))
}

fn answer(window: usize, button: usize) -> bool {
    super::on_main() && submit(Source::Question(window), || Ok(event::lookup(window, button)), |order| order.submit(&hooked_memory()))
}

/// A control without a binding still has its ordinary receiver. Once the
/// binding is recognized even a refused or faulted send consumes this
/// click. In particular, the game closes a question only *after* posting.
fn submit<T>(source: Source, lookup: impl FnOnce() -> Result<Option<T>>, send: impl FnOnce(T) -> Result<()>) -> bool {
    if SENDING.with_borrow(|stack| stack.contains(&source)) {
        return true;
    }
    let result = match lookup() {
        Ok(None) => return false,
        Err(error) => Err(error),
        Ok(Some(order)) => sending(source, || send(order)),
    };
    if let Err(error) = result {
        log!("drawing: skipped click on {source:?}: {error}");
    }
    true
}

fn sending(source: Source, send: impl FnOnce() -> Result<()>) -> Result<()> {
    struct Sending;
    impl Drop for Sending {
        fn drop(&mut self) {
            SENDING.with_borrow_mut(Vec::pop);
        }
    }
    SENDING.with_borrow_mut(|stack| stack.push(source));
    let _sending = Sending;
    send()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unbound_click_goes_back_to_the_original_listener() {
        let source = Source::Decision(1);
        assert!(!submit(source, || Ok(None::<()>), |_| unreachable!()));
        assert!(submit(source, || Err("retired".into()), |_: ()| unreachable!()));
        assert!(submit(source, || Ok(Some(())), |_| Err("fault after posting".into())));
    }

    #[test]
    fn a_native_send_may_reenter_another_control_but_not_its_own() {
        let source = Source::Question(1);
        let mut sent = Vec::new();
        assert!(submit(
            source,
            || Ok(Some(2)),
            |option| {
                sent.push(option);
                assert!(submit(
                    Source::Decision(1),
                    || Ok(Some(3)),
                    |choice| {
                        sent.push(choice);
                        assert!(submit(source, || unreachable!(), |_: ()| unreachable!()));
                        Ok(())
                    }
                ));
                Ok(())
            }
        ));
        assert_eq!(sent, [2, 3]);
        assert!(!submit(source, || Ok(None::<()>), |_| unreachable!()));
    }
}
