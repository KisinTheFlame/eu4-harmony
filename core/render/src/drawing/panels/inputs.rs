//! One FIFO before the executor takes ownership. Only Full is retryable.
//! Retain owned intent, never an event node, lease, or borrowed GUI object.
use super::{world_executor, BusTicket, InputSerial, OrderedInput, PublicationRoot, SubmitRefusal, MAX_ORDERED_INPUTS};
use eu4_harmony_core_native::memory::Memory;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
};

type Retry = dyn Fn(&Memory, usize, InputSerial) -> Result<(), SubmitRefusal>;

struct PendingInput {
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
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

struct Drain;
impl Drop for Drain {
    fn drop(&mut self) {
        BUSY.set(false);
    }
}

fn current(root: PublicationRoot) -> bool {
    world_executor().active_context().is_some_and(|ctx| ctx.root().same_context(&root))
}

impl GuiInputs {
    pub(in crate::drawing) fn has_pending() -> bool {
        // A native callback can reenter while the head is outside the queue.
        BUSY.get() || PENDING.with_borrow(|queue| !queue.is_empty())
    }

    pub(in crate::drawing) fn clear() {
        PENDING.take();
    }

    /// The immediate path may use a borrowed scene. The retry must resolve
    /// live controls anew. Neither may return Full after posting any input.
    pub fn submit<T>(
        root: PublicationRoot,
        serial: InputSerial,
        now: impl FnOnce() -> Result<T, SubmitRefusal>,
        retry: impl Fn(&Memory, usize, InputSerial) -> Result<(), SubmitRefusal> + 'static,
    ) -> Result<Admission<T>, SubmitRefusal> {
        if !current(root) {
            return Err(SubmitRefusal::Expired);
        }
        // Reserve the head across native calls. A sound or setter can
        // synchronously reenter input handling while the head is in flight.
        let first = PENDING.with_borrow(VecDeque::is_empty) && !BUSY.replace(true);
        let _guard = first.then(|| Drain);
        if first {
            match now() {
                Err(SubmitRefusal::Full) => {}
                result => return result.map(Admission::Accepted),
            }
            if !current(root) {
                return Err(SubmitRefusal::Expired);
            }
        }
        PENDING.with_borrow_mut(|queue| {
            if !first && queue.len() + usize::from(BUSY.get()) >= MAX_ORDERED_INPUTS {
                return Err(SubmitRefusal::Full);
            }
            let item = PendingInput { root, serial, retry: Box::new(retry) };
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
        Self::submit(
            root,
            serial,
            || world_executor().submit_batch((*inputs).clone()),
            move |_, _, _| world_executor().submit_batch((*owned).clone()).map(drop),
        )
    }

    pub fn retry(m: &Memory, idler: usize) {
        if BUSY.replace(true) {
            return;
        }
        let _guard = Drain;
        // Inputs produced by nested native calls wait until the next pass.
        for _ in 0..PENDING.with_borrow(VecDeque::len) {
            let Some(item) = PENDING.with_borrow_mut(VecDeque::pop_front) else {
                break;
            };
            if !current(item.root) {
                continue;
            }
            match (item.retry)(m, idler, item.serial) {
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
    pub fn pending_serial() -> Option<InputSerial> {
        PENDING.with_borrow(|q| q.front().map(|p| p.serial))
    }
}
