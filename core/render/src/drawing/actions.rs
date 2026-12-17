//! A click on a published control carries its original binding until the
//! next exclusive interface pass. Only then may we resolve native objects
//! and call the game's sender. The session still executes its own queue.
mod decision;
mod event;
mod queue;
mod taxes;

pub(super) use queue::generation;
pub(super) use queue::replay;
pub use queue::{war_taxes, BoundAction, Refusal, Status, Ticket};
pub(super) use taxes::displayed_war_taxes;

use super::panels;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{hooked_memory, memory::Memory, points::Point};
use std::{cell::RefCell, collections::BTreeMap, sync::Mutex};

// Native constructors publish their command once. The owner is only a
// lookup key. A destructor running after address reuse must leave the
// replacement's registration intact. No listener lock crosses a game call.
static LISTENERS: Mutex<BTreeMap<usize, BoundAction>> = Mutex::new(BTreeMap::new());

struct Listener {
    owner: usize,
    action: BoundAction,
}

impl Listener {
    fn publish(owner: usize, order: queue::Order) -> Self {
        let action = queue::bind(order);
        LISTENERS.lock().unwrap().insert(owner, action);
        Self { owner, action }
    }

    fn current(&self) -> bool {
        published(self.owner) == Some(self.action)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let mut listeners = LISTENERS.lock().unwrap();
        if listeners.get(&self.owner) == Some(&self.action) {
            listeners.remove(&self.owner);
        }
    }
}

pub(super) fn published(owner: usize) -> Option<BoundAction> {
    LISTENERS.lock().unwrap().get(&owner).copied()
}

impl BoundAction {
    pub(super) fn current(self, m: &Memory, owner: usize) -> Result<Option<Self>> {
        match self.order {
            queue::Order::WarTaxes { .. } => taxes::current_war_taxes(m),
            _ => Ok(published(owner)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Ready(BoundAction),
    Stale,
    Row(panels::Row),
}

impl Command {
    pub(super) fn navigation(intent: panels::Intent) -> Self {
        Self::Ready(queue::bind(queue::Order::Navigate(intent)))
    }

    pub(super) fn intent(self) -> Option<panels::Intent> {
        match self {
            Self::Ready(BoundAction { order: queue::Order::Navigate(intent), .. }) => Some(intent),
            _ => None,
        }
    }
}

/// One credential for local dispatch, shortcuts, deferred input and
/// release across frames. Only page controls need a navigation context.
#[derive(Clone, PartialEq, Eq)]
pub struct Action {
    page: Option<panels::Context>,
    value: Command,
}

impl From<BoundAction> for Action {
    fn from(order: BoundAction) -> Self {
        Self { page: None, value: Command::Ready(order) }
    }
}

impl Action {
    pub(super) fn page(page: panels::Context, value: Command) -> Self {
        Self { page: Some(page), value }
    }

    pub fn resolve(idler: usize, owner: usize) -> Option<Self> {
        panels::resolve(idler, owner).or_else(|| published(owner).map(Self::from))
    }

    pub fn local(&self) -> bool {
        !matches!(self.value, Command::Row(_))
    }

    /// Called only during exclusive native dispatch, with a freshly
    /// identified receiver. A held action never supplies a live pointer.
    pub fn still_bound(&self, m: &Memory, owner: usize) -> Result<bool> {
        let now = match (&self.page, self.value) {
            (Some(page), _) => page.current(m, owner, self.value)?,
            (None, Command::Ready(order)) => order.current(m, owner)?.map(Command::Ready),
            _ => None,
        };
        let valid = match (self.value, now) {
            (Command::Ready(order), Some(Command::Ready(current))) => order.accepts_native(Some(current)),
            (Command::Row(row), Some(Command::Row(current))) => row == current,
            _ => false,
        };
        #[cfg(feature = "dev")]
        if !valid {
            log!("drawing: GUI binding owner={owner:x} expected={:?} current={now:?}", self.value);
        }
        Ok(valid)
    }

    pub fn trace(&self, owner: usize, edge: &str, result: &str) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static TRACES: AtomicU32 = AtomicU32::new(0);
        if !super::interaction::TRACE_BUTTONS || TRACES.fetch_add(1, Ordering::Relaxed) >= 2048 {
            return;
        }
        match self.value {
            Command::Row(row) => log!("drawing: GUI row {row:?} owner={owner:x} edge={edge} result={result}"),
            Command::Ready(order) => log!("drawing: GUI binding {order:?} owner={owner:x} edge={edge} result={result}"),
            _ => {}
        }
    }

    /// Only a local change in navigation requires a new candidate walk.
    pub fn apply(&self, m: &Memory, idler: usize) -> Result<bool> {
        match self.value {
            Command::Stale => Ok(false),
            Command::Row(_) => Err("row requires native dispatch".into()),
            Command::Ready(order) => {
                if let Some(intent) = self.value.intent() {
                    panels::apply(m, idler, intent, order)?;
                    return Ok(true);
                }
                let _ = order.enqueue();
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
    event::reset();
    decision::reset();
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

/// A control without a binding still has its ordinary listener. Once the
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
