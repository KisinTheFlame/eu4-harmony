//! Bind an order when the game builds its control. Only the native click
//! listener may submit it, at the same point in the original dispatch. Keep
//! the native command queue as the sole owner of order and execution.
mod decision;
mod event;

use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{hooked_memory, points::Point};
use std::cell::RefCell;

pub(super) fn points() -> Vec<Point> {
    let mut points = event::points();
    points.extend(decision::points());
    points
}

pub(super) fn reset() {
    event::reset();
    decision::reset();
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
        Ok(Some(order)) => {
            struct Sending;
            impl Drop for Sending {
                fn drop(&mut self) {
                    SENDING.with_borrow_mut(Vec::pop);
                }
            }
            SENDING.with_borrow_mut(|stack| stack.push(source));
            let _sending = Sending;
            send(order)
        }
    };
    if let Err(error) = result {
        log!("drawing: skipped click on {source:?}: {error}");
    }
    true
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
