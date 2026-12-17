//! The scheduler lends the world to a native frame. Each page may bind
//! only its latest refresh during that loan. Reentering another page
//! does not interrupt a native row setter on the first one.
use super::{culture, current, generation, Access, FRAME};
use eu4_harmony_core_base::Result;
use std::cell::Cell;
use std::marker::PhantomData;
use std::rc::Rc;

#[derive(Clone, Copy)]
pub(super) enum View {
    Culture,
    Opinions,
    Ledger,
}

thread_local! {
    static REVISIONS: [Cell<u64>; 3] = const { [const { Cell::new(0) }; 3] };
}

fn advance(revision: &Cell<u64>) -> u64 {
    let next = revision.get().wrapping_add(1);
    revision.set(next);
    next
}

// A nested frame may replace controls. Restore the ability to start
// another refresh on return, never the ability to finish a stale one.
pub(super) fn revoke() {
    REVISIONS.with(|views| {
        for revision in views {
            advance(revision);
        }
    });
}

pub(super) struct Refresh {
    view: View,
    revision: u64,
    generation: u64,
    constructor: Option<usize>,
    _main: PhantomData<Rc<()>>,
}

impl Refresh {
    fn begin(view: View, generation: u64, constructor: Option<usize>) -> Self {
        let revision = REVISIONS.with(|views| advance(&views[view as usize]));
        Self { view, revision, generation, constructor, _main: PhantomData }
    }

    pub(super) fn scheduled(view: View) -> Option<Self> {
        let Access::Scheduled(world) = FRAME.get() else { return None };
        let refresh = Self::begin(view, world, None);
        refresh.valid().then_some(refresh)
    }

    pub(super) fn initial(page: usize) -> Option<Self> {
        if FRAME.get() == Access::Suspended || !culture::initial::active(page) {
            return None;
        }
        Some(Self::begin(View::Culture, generation(), Some(page)))
    }

    fn latest(&self) -> bool {
        REVISIONS.with(|views| views[self.view as usize].get() == self.revision)
    }

    pub(super) fn valid(&self) -> bool {
        self.latest()
            && match self.constructor {
                Some(page) => self.generation == generation() && culture::initial::active(page),
                None => current(self.generation) && super::super::main_holds(),
            }
    }

    // Between native calls the main thread cannot surrender its loan.
    // Check revocation without taking the world executor's lock for
    // every province in the initial assimilation list.
    pub(super) fn check_read(&self) -> Result<()> {
        (self.latest() && self.generation == generation()).then_some(()).ok_or_else(|| "page refresh expired".into())
    }

    pub(super) fn check(&self) -> Result<()> {
        self.valid().then_some(()).ok_or_else(|| "page refresh expired".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::ui::{data::Opinions, frame, reset, suspend, Tag};
    use eu4_harmony_core_native::{memory::Memory, objects::Country};

    #[test]
    fn only_new_refreshes_can_use_a_restored_frame() {
        assert_eq!(FRAME.get(), Access::Outside);
        let world = generation();
        let begin = |view| Refresh::begin(view, world, None);
        let outer = frame();
        let first = begin(View::Opinions);
        let m = Memory { base: 0 };
        let values = [8i16, -78];
        let bounds = [values.as_ptr() as usize, values.as_ptr_range().end as usize];
        let country = Country::from_addr(bounds.as_ptr() as usize - Country::OPINION_CACHE).unwrap();
        let column = Opinions::new(&first, &m, country).unwrap();
        let other = begin(View::Culture);
        assert_eq!(column.get(Tag(1 << 32)).unwrap(), -78);
        assert_eq!(column.get(Tag(2 << 32)).unwrap(), 0);
        let second = begin(View::Opinions);
        assert!(column.get(Tag(1 << 32)).is_err());
        std::hint::black_box((values, bounds));
        assert!(second.latest() && other.latest());
        {
            let _nested = frame();
            assert!(!second.latest() && !other.latest());
        }
        assert!(!second.latest());
        let ledger = begin(View::Ledger);
        {
            let _native = suspend();
            assert!(Refresh::scheduled(View::Ledger).is_none());
            assert!(Refresh::initial(1).is_none());
            assert!(!ledger.latest());
        }
        assert_eq!(FRAME.get(), Access::Scheduled(world));
        assert!(!ledger.latest());
        let revoked = begin(View::Ledger);
        assert!(revoked.check_read().is_ok());
        reset();
        assert!(revoked.check_read().is_err());
        assert_ne!(FRAME.get(), Access::Scheduled(generation()));
        drop(outer);
        assert_eq!(FRAME.get(), Access::Outside);
        let _next = frame();
        assert_eq!(FRAME.get(), Access::Scheduled(generation()));
    }
}
