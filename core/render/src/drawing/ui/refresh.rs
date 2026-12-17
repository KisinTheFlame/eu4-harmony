//! The scheduler owns the world only between a successful poll and
//! handoff. Within that interval a native update or a draft preparation
//! can start page walks. Neither the presentation lock nor an idle worker
//! alone proves ownership.
use super::generation;
use crate::drawing::{self, staged, Scheduler, TURN, WORLD_EXECUTOR};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, objects::World};
use std::{cell::Cell, marker::PhantomData, rc::Rc};

#[derive(Clone, Copy)]
enum Source {
    Normal,
    Hidden(u64),
    Initial(usize),
}

#[derive(Clone, Copy)]
struct Owner {
    m: Memory,
    world: World,
    idler: usize,
    generation: u64,
    #[cfg(test)]
    testing: bool,
}

impl Owner {
    fn acquire(m: &Memory, idler: usize) -> Option<Self> {
        let generation = generation();
        if !drawing::on_main() || !drawing::drawing_on() || !WORLD_EXECUTOR.main_owns() {
            return None;
        }
        let world = if idler == 0 {
            // The first page constructor can precede idler installation.
            let world = World::current(m).ok()??;
            if world.clearing(m).ok()? {
                return None;
            }
            world
        } else {
            drawing::idler_owners(m, idler)?.world
        };
        Some(Self {
            m: *m,
            world,
            idler,
            generation,
            #[cfg(test)]
            testing: false,
        })
    }

    fn current(self, source: Source) -> bool {
        if self.generation != generation() || TURN.with(Scheduler::cancelled) {
            return false;
        }
        let Source::Hidden(sequence) = source else { return true };
        #[cfg(test)]
        if self.testing {
            return sequence == TEST_SEQUENCE.get();
        }
        staged::resource_frame_current(sequence)
    }

    fn valid(self, source: Source) -> bool {
        if !self.current(source) {
            return false;
        }
        #[cfg(test)]
        if self.testing {
            return World::current(&self.m) == Ok(Some(self.world));
        }
        let owns = match source {
            Source::Initial(_) => self.idler == 0 && WORLD_EXECUTOR.can_pace_idle(),
            Source::Normal | Source::Hidden(_) => self.idler != 0 && drawing::main_holds(),
        };
        owns && Self::acquire(&self.m, self.idler).is_some_and(|now| now.world == self.world && now.generation == self.generation)
    }
}

#[derive(Clone, Copy)]
enum Access {
    Outside,
    Suspended,
    Owner(Owner),
    Sampling(Owner, Source),
    Interrupted(Owner, Source),
    Expired(Source),
}

thread_local! {
    static ACCESS: Cell<Access> = const { Cell::new(Access::Outside) };
    static REVISION: Cell<u64> = const { Cell::new(0) };
}

fn advance() -> u64 {
    let next = REVISION.get().wrapping_add(1);
    REVISION.set(next);
    next
}

pub(in crate::drawing) struct Scope(Access, PhantomData<Rc<()>>);

fn enter(next: Access) -> Scope {
    advance();
    let previous = match ACCESS.replace(next) {
        // No new sample can start on return. An interrupted owner can
        // still undo temporary writes to objects it verifies again.
        Access::Sampling(owner, source) => Access::Interrupted(owner, source),
        other => other,
    };
    Scope(previous, PhantomData)
}

impl Drop for Scope {
    fn drop(&mut self) {
        advance();
        ACCESS.set(self.0);
    }
}

pub(in crate::drawing) fn suspend() -> Scope {
    enter(Access::Suspended)
}

pub(in crate::drawing) fn owner(m: &Memory, idler: usize) -> Scope {
    if idler == 0 || !drawing::main_holds() {
        return suspend();
    }
    enter(Owner::acquire(m, idler).map_or(Access::Suspended, Access::Owner))
}

fn begin(source: Source) -> Scope {
    let access = match ACCESS.get() {
        Access::Owner(owner) if owner.valid(source) => Access::Sampling(owner, source),
        _ => Access::Expired(source),
    };
    enter(access)
}

pub(in crate::drawing) fn frame(idler: usize) -> Scope {
    if !matches!(ACCESS.get(), Access::Owner(owner) if owner.idler == idler) {
        return enter(Access::Expired(Source::Normal));
    }
    begin(Source::Normal)
}

pub(in crate::drawing) fn prepare(sequence: u64) -> Result<Scope> {
    let scope = begin(Source::Hidden(sequence));
    check()?;
    Ok(scope)
}

// A loan can validate a continuously hidden page, but cannot repeat
// the work of opening it in the middle of a day.
pub(in crate::drawing) fn can_update_hidden() -> Result<bool> {
    let owner = active().ok_or("missing UI owner")?;
    Ok(matches!(ACCESS.get(), Access::Sampling(_, Source::Hidden(_)))
        && !TURN.with(Scheduler::borrowed)
        && owner.m.u8(owner.world.addr() + drawing::WORLD_IN_MID_DAY)? == 0)
}

// A constructor is identified by its verified return address. A display
// turn, an unmediated update or another constructor must not inherit it.
pub(super) fn initial(m: &Memory, page: usize) -> Option<Scope> {
    if !matches!(ACCESS.get(), Access::Outside) || page == 0 {
        return None;
    }
    let owner = Owner::acquire(m, 0)?;
    let source = Source::Initial(page);
    owner.valid(source).then(|| enter(Access::Sampling(owner, source)))
}

fn active() -> Option<Owner> {
    let Access::Sampling(owner, source) = ACCESS.get() else { return None };
    if !owner.valid(source) {
        advance();
        ACCESS.set(Access::Expired(source));
        return None;
    }
    Some(owner)
}

// A nested frame hook can return immediately without replacing the
// world. In that case temporary page state still needs to be put back.
// This check neither issues a Refresh nor changes ACCESS.
pub(super) fn restoration(m: &Memory, idler: usize) -> Result<()> {
    match ACCESS.get() {
        Access::Sampling(owner, source @ Source::Hidden(_)) | Access::Interrupted(owner, source @ Source::Hidden(_))
            if owner.m.base == m.base && owner.idler == idler && owner.valid(source) =>
        {
            Ok(())
        }
        _ => Err("UI draft retired during page update".into()),
    }
}

pub(in crate::drawing) fn check() -> Result<()> {
    active().map(|_| ()).ok_or_else(|| match ACCESS.get() {
        Access::Expired(Source::Hidden(_)) => "UI draft expired".into(),
        _ => "UI sampling expired".into(),
    })
}

/// Only the latest walk may finish. Advancing on entry also revokes a
/// walk which has temporarily removed its cursor to call native code.
pub(super) struct Refresh {
    revision: u64,
    _main: PhantomData<Rc<()>>,
}

impl Refresh {
    pub(super) fn scheduled() -> Option<Self> {
        Self::start(None)
    }

    pub(super) fn assimilation(page: usize) -> Option<Self> {
        Self::start(Some(page))
    }

    fn start(page: Option<usize>) -> Option<Self> {
        let revision = advance();
        active()?;
        if let Access::Sampling(_, Source::Initial(expected)) = ACCESS.get() {
            if page != Some(expected) {
                return None;
            }
        }
        Some(Self { revision, _main: PhantomData })
    }

    fn owner(&self) -> Option<Owner> {
        if self.revision != REVISION.get() {
            return None;
        }
        active()
    }

    pub(super) fn valid(&self) -> bool {
        self.owner().is_some()
    }

    // The main thread cannot surrender ownership between native calls.
    // Reset and draft generations are atomic even during an index walk.
    pub(super) fn check_read(&self) -> Result<()> {
        let current = self.revision == REVISION.get() && matches!(ACCESS.get(), Access::Sampling(owner, source) if owner.current(source));
        current.then_some(()).ok_or_else(|| "page refresh expired".into())
    }

    pub(super) fn check(&self) -> Result<()> {
        self.valid().then_some(()).ok_or_else(|| "page refresh expired".into())
    }

    pub(super) fn world(&self, m: &Memory) -> Result<World> {
        let owner = self.owner().ok_or("page refresh expired")?;
        (owner.m.base == m.base).then_some(owner.world).ok_or_else(|| "page image changed".into())
    }
}

#[cfg(feature = "dev")]
pub(super) fn source() -> &'static str {
    match ACCESS.get() {
        Access::Sampling(_, source) | Access::Interrupted(_, source) | Access::Expired(source) => match source {
            Source::Normal => "normal",
            Source::Hidden(_) => "hidden",
            Source::Initial(_) => "initial",
        },
        _ => "outside",
    }
}

#[cfg(test)]
thread_local! {
    static TEST_SEQUENCE: Cell<u64> = const { Cell::new(1) };
}

#[cfg(test)]
pub(in crate::drawing) struct TestOwner {
    _scope: Scope,
    _world: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
pub(in crate::drawing) fn test_owner(m: &Memory, idler: usize) -> TestOwner {
    // The real reset hook clears process-wide state. Serialize just the
    // tests which stand in for the one main thread holding that world.
    static MAIN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let lock = MAIN.lock().unwrap_or_else(|e| e.into_inner());
    TEST_SEQUENCE.set(1);
    let world = World::current(m).unwrap().unwrap();
    let owner = Owner { m: *m, world, idler, generation: generation(), testing: true };
    TestOwner { _scope: enter(Access::Owner(owner)), _world: lock }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::ui::{data::Opinions, Tag};
    use eu4_harmony_core_native::{
        objects::{campaign::globals, Country},
        test_image::{Image, Object},
    };

    fn image() -> (Image, Object) {
        eu4_harmony_core_native::points::register_checked(&drawing::tests::declared());
        let image = Image::new();
        let world = Object::new(World::CLEARING + 1);
        image.u64(globals::WORLD, world.at() as u64);
        (image, world)
    }

    #[test]
    fn normal_and_hidden_walks_borrow_the_same_table_but_never_the_same_permit() {
        let (image, world) = image();
        let m = image.memory();
        let _owner = test_owner(m, 1);
        let country = Object::new(Country::OPINION_CACHE_END + 8);
        let values = [8i16, -78];
        country.set(Country::OPINION_CACHE, &values.as_ptr().addr().to_le_bytes());
        country.set(Country::OPINION_CACHE_END, &values.as_ptr_range().end.addr().to_le_bytes());
        let country = Country::from_addr(country.at()).unwrap();
        assert!(Refresh::scheduled().is_none());
        {
            let _wrong_idler = frame(2);
            assert!(Refresh::scheduled().is_none());
        }
        for hidden in [false, true] {
            let scope = if hidden { prepare(1).unwrap() } else { frame(1) };
            assert_eq!(can_update_hidden(), Ok(hidden));
            world.set(drawing::WORLD_IN_MID_DAY, &[1]);
            assert_eq!(can_update_hidden(), Ok(false));
            world.set(drawing::WORLD_IN_MID_DAY, &[0]);
            let first = Refresh::scheduled().unwrap();
            assert_eq!(first.world(m).unwrap().addr(), world.at());
            let column = Opinions::new(&first, m, country).unwrap();
            assert_eq!(column.get(Tag(1 << 32)).unwrap(), -78);
            assert_eq!(column.get(Tag(2 << 32)).unwrap(), 0);
            let second = Refresh::scheduled().unwrap();
            assert!(column.get(Tag(1 << 32)).is_err());
            assert!(second.valid());
            drop(scope);
            assert!(!second.valid());
            assert!(Refresh::scheduled().is_none());
        }
        std::hint::black_box(values);
    }

    #[test]
    fn display_or_reentry_cannot_acquire_or_restore_the_interrupted_draft() {
        let (image, _world) = image();
        let m = image.memory();
        let _owner = test_owner(m, 1);
        let _draft = prepare(1).unwrap();
        let walk = Refresh::scheduled().unwrap();
        {
            let _display = suspend();
            assert!(!walk.valid());
            assert!(prepare(1).is_err());
            assert!(initial(m, 17).is_none());
            let _nested = frame(1);
            assert!(Refresh::assimilation(17).is_none());
            assert!(Refresh::scheduled().is_none());
        }
        assert!(walk.check_read().is_err());
        assert!(check().is_err());
        assert!(restoration(m, 1).is_ok());
        assert!(restoration(m, 2).is_err());
        assert!(Refresh::scheduled().is_none());
    }

    #[test]
    fn a_replaced_world_or_a_reset_at_the_same_address_revokes_all_reads() {
        let (image, world) = image();
        let m = image.memory();
        let _owner = test_owner(m, 1);
        {
            let _scope = frame(1);
            let walk = Refresh::scheduled().unwrap();
            image.u64(globals::WORLD, 0);
            assert!(!walk.valid());
            image.u64(globals::WORLD, world.at() as u64);
            assert!(walk.check_read().is_err());
            assert!(Refresh::scheduled().is_none());
        }
        {
            let _draft = prepare(1).unwrap();
            let walk = Refresh::scheduled().unwrap();
            TEST_SEQUENCE.set(2);
            assert!(walk.check_read().is_err());
            assert!(!walk.valid());
            assert!(check().is_err());
        }
        assert!(prepare(1).is_err());
        {
            let _draft = prepare(2).unwrap();
            let walk = Refresh::scheduled().unwrap();
            {
                let _nested = suspend();
                crate::drawing::ui::reset();
            }
            assert!(walk.check_read().is_err());
            assert!(check().is_err());
            assert!(restoration(m, 1).is_err());
            assert!(Refresh::scheduled().is_none());
        }
        assert!(prepare(2).is_err());
        let _scope = frame(1);
        assert!(Refresh::scheduled().is_none());
    }

    #[test]
    fn only_the_constructing_page_can_sample_before_the_first_frame() {
        let (image, _world) = image();
        let _owner = test_owner(image.memory(), 0);
        let Access::Owner(owner) = ACCESS.get() else { unreachable!() };
        let _constructor = enter(Access::Sampling(owner, Source::Initial(17)));
        assert!(Refresh::scheduled().is_none());
        assert!(Refresh::assimilation(18).is_none());
        let initial = Refresh::assimilation(17).unwrap();
        assert!(initial.valid());
        drop(suspend());
        assert!(!initial.valid());
        assert!(Refresh::assimilation(17).is_none());
    }
}
