//! One FIFO before the executor takes ownership. Only Full is retryable.
//! Retain owned intent, never an event node, lease, or borrowed GUI object.
use super::{world_executor, BusTicket, InputSerial, OrderedInput, PublicationRoot, SubmitRefusal, MAX_ORDERED_INPUTS};
use eu4_harmony_core_native::memory::Memory;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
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

thread_local! {
    static PENDING: RefCell<VecDeque<PendingInput>> = const { RefCell::new(VecDeque::new()) };
    static BUSY: Cell<Option<Reservation>> = const { Cell::new(None) };
}

struct Drain;
impl Drop for Drain {
    fn drop(&mut self) {
        BUSY.set(None);
        let head = PENDING.with_borrow(|q| q.front().map(|p| p.order));
        world_executor().set_pending_gui_head_order(head);
    }
}

fn current(root: PublicationRoot) -> bool {
    world_executor().active_context().is_some_and(|ctx| ctx.root().same_context(&root))
}

impl GuiInputs {
    pub(in crate::drawing) fn has_pending() -> bool {
        // Native code may reenter while the head is outside the queue.
        BUSY.get().is_some() || PENDING.with_borrow(|queue| !queue.is_empty())
    }

    // Called under the mailbox lock. The same transition clears its GUI head.
    pub(in crate::drawing) fn clear() {
        PENDING.take();
    }

    /// Only the serial currently being attempted owns the reserved position.
    /// An unrelated submission from a nested native call gets its own order.
    pub(in crate::drawing) fn reserved_order(serial: InputSerial) -> Option<u64> {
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
        if !current(root) {
            return Err(SubmitRefusal::Expired);
        }
        let busy = BUSY.get().is_some();
        let len = PENDING.with_borrow(VecDeque::len);
        if len + usize::from(busy) >= MAX_ORDERED_INPUTS {
            return Err(SubmitRefusal::Full);
        }
        let order = world_executor().reserve_admission_orders(count).ok_or(SubmitRefusal::Expired)?;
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

    pub(in crate::drawing) fn batch(root: PublicationRoot, inputs: Vec<OrderedInput>) -> Result<Admission<Vec<BusTicket>>, SubmitRefusal> {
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
            |first| world_executor().submit_batch_with_first_order((*inputs).clone(), Some(first)),
            move |_, _, _, first| world_executor().submit_batch_with_first_order((*owned).clone(), Some(first)).map(drop),
        )
    }

    pub fn retry(m: &Memory, idler: usize) {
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

    #[cfg(test)]
    pub(in crate::drawing) fn fill_for_test(root: PublicationRoot) {
        for _ in 0..MAX_ORDERED_INPUTS {
            let result = Self::submit(root, world_executor().next_input_serial(), || Err::<(), _>(SubmitRefusal::Full), |_, _, _| Ok(()));
            assert_eq!(result, Ok(Admission::Deferred));
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn pending_serial() -> Option<InputSerial> {
        PENDING.with_borrow(|q| q.front().map(|p| p.serial))
    }
}
