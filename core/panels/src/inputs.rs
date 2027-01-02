//! One FIFO before the executor takes ownership. Only Full is retryable.
//! Retain owned intent, never an event node, lease, or borrowed GUI object.
use super::{panel_bus, BusTicket, InputSerial, OrderedInput, PublicationRoot, SubmitRefusal, MAX_ORDERED_INPUTS};
#[cfg(test)]
use crate::host::PanelBus as _;
use eu4_harmony_core_native::memory::Memory;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    sync::atomic::{AtomicU64, Ordering},
};

type Retry = dyn Fn(&Memory, usize, InputSerial, u64) -> Result<(), SubmitRefusal>;

#[derive(Clone, Copy)]
struct Reservation {
    serial: InputSerial,
    order: u64,
}

struct PendingInput {
    order: u64,
    root: PublicationRoot,
    serial: InputSerial,
    retry: Box<Retry>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Admission<T> {
    Accepted(T),
    Deferred,
}

pub struct GuiInputs;

static CLEAR_EPOCH: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static PENDING: RefCell<VecDeque<PendingInput>> = const { RefCell::new(VecDeque::new()) };
    static BUSY: Cell<Option<Reservation>> = const { Cell::new(None) };
    static OBSERVED_CLEAR: Cell<u64> = const { Cell::new(0) };
}

fn sync_cleared() {
    let epoch = CLEAR_EPOCH.load(Ordering::Acquire);
    if OBSERVED_CLEAR.get() != epoch {
        OBSERVED_CLEAR.set(epoch);
        PENDING.take();
    }
}

struct Drain;
impl Drop for Drain {
    fn drop(&mut self) {
        BUSY.set(None);
        let head = PENDING.with_borrow(|q| q.front().map(|p| p.order));
        panel_bus().set_pending_gui_head_order(head);
    }
}

fn current(root: PublicationRoot) -> bool {
    panel_bus().active_context().is_some_and(|ctx| ctx.root().same_context(&root))
}

impl GuiInputs {
    pub fn has_pending() -> bool {
        sync_cleared();
        // Native code may reenter while the head is outside the queue.
        BUSY.get().is_some() || PENDING.with_borrow(|queue| !queue.is_empty())
    }

    // Called under the mailbox lock. The same transition clears its GUI head.
    pub fn clear() {
        let epoch = CLEAR_EPOCH.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        if super::on_gui_thread() {
            OBSERVED_CLEAR.set(epoch);
            PENDING.take();
        }
    }

    /// Only the serial currently being attempted owns the reserved position.
    /// An unrelated submission from a nested native call gets its own order.
    pub fn reserved_order(serial: InputSerial) -> Option<u64> {
        BUSY.get().filter(|head| head.serial == serial).map(|head| head.order)
    }

    /// The immediate path may use a borrowed scene. The retry must resolve
    /// live controls anew. Neither may return Full after posting any input.
    pub fn submit<T>(
        root: PublicationRoot,
        serial: InputSerial,
        now: impl FnOnce() -> Result<T, SubmitRefusal>,
        retry: impl Fn(&Memory, usize, InputSerial) -> Result<(), SubmitRefusal> + 'static,
    ) -> Result<Admission<T>, SubmitRefusal> {
        Self::submit_range(root, serial, 1, |_| now(), move |m, idler, serial, _| retry(m, idler, serial))
    }

    fn submit_range<T>(
        root: PublicationRoot,
        serial: InputSerial,
        count: usize,
        now: impl FnOnce(u64) -> Result<T, SubmitRefusal>,
        retry: impl Fn(&Memory, usize, InputSerial, u64) -> Result<(), SubmitRefusal> + 'static,
    ) -> Result<Admission<T>, SubmitRefusal> {
        sync_cleared();
        if !current(root) {
            return Err(SubmitRefusal::Expired);
        }
        let busy = BUSY.get().is_some();
        let len = PENDING.with_borrow(VecDeque::len);
        if len + usize::from(busy) >= MAX_ORDERED_INPUTS {
            return Err(SubmitRefusal::Full);
        }
        let order = panel_bus().reserve_admission_orders(count).ok_or(SubmitRefusal::Expired)?;
        let first = len == 0 && !busy;
        let _guard = first.then(|| {
            BUSY.set(Some(Reservation { serial, order }));
            Drain
        });
        if first {
            match now(order) {
                Err(SubmitRefusal::Full) => {}
                result => return result.map(Admission::Accepted),
            }
            sync_cleared();
            if !current(root) {
                return Err(SubmitRefusal::Expired);
            }
        }
        PENDING.with_borrow_mut(|queue| {
            let item = PendingInput { root, serial, order, retry: Box::new(retry) };
            if first {
                queue.push_front(item);
            } else {
                queue.push_back(item);
            }
            Ok(Admission::Deferred)
        })
    }

    pub fn batch(root: PublicationRoot, inputs: Vec<OrderedInput>) -> Result<Admission<Vec<BusTicket>>, SubmitRefusal> {
        if inputs.is_empty() || inputs.len() > MAX_ORDERED_INPUTS {
            return Err(SubmitRefusal::Full);
        }
        let serial = inputs[0].serial;
        let inputs = std::rc::Rc::new(inputs);
        let owned = inputs.clone();
        Self::submit_range(
            root,
            serial,
            inputs.len(),
            |first| panel_bus().submit_batch_with_first_order((*inputs).clone(), Some(first)),
            move |_, _, _, first| panel_bus().submit_batch_with_first_order((*owned).clone(), Some(first)).map(drop),
        )
    }

    pub fn retry(m: &Memory, idler: usize) {
        sync_cleared();
        if BUSY.get().is_some() {
            return;
        }
        // Inputs produced by nested native calls wait until the next pass.
        for _ in 0..PENDING.with_borrow(VecDeque::len) {
            let Some(item) = PENDING.with_borrow_mut(VecDeque::pop_front) else {
                break;
            };
            BUSY.set(Some(Reservation { serial: item.serial, order: item.order }));
            let _guard = Drain;
            if !current(item.root) {
                continue;
            }
            match (item.retry)(m, idler, item.serial, item.order) {
                Err(SubmitRefusal::Full) if current(item.root) => {
                    PENDING.with_borrow_mut(|queue| queue.push_front(item));
                    break;
                }
                Ok(()) | Err(SubmitRefusal::Expired) => {}
                Err(e) => eu4_harmony_core_base::log_once!("drawing: GUI input refused: {e:?}"),
            }
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn fill_for_test(root: PublicationRoot) {
        for _ in 0..MAX_ORDERED_INPUTS {
            let result = Self::submit(root, panel_bus().next_input_serial(), || Err::<(), _>(SubmitRefusal::Full), |_, _, _| Ok(()));
            assert_eq!(result, Ok(Admission::Deferred));
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn pending_serial() -> Option<InputSerial> {
        sync_cleared();
        PENDING.with_borrow(|q| q.front().map(|p| p.serial))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{test_publication_lock, Revision, SessionId, Tag, Viewer};

    #[test]
    fn off_gui_clear_retires_deferred_gui_inputs() {
        let _guard = test_publication_lock();
        let bus = panel_bus();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let root = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        GuiInputs::fill_for_test(root);
        assert!(GuiInputs::has_pending());

        std::thread::spawn(|| {
            assert!(!crate::on_gui_thread());
            GuiInputs::clear();
        })
        .join()
        .unwrap();

        assert!(!GuiInputs::has_pending());
        assert!(GuiInputs::pending_serial().is_none());
    }
}
