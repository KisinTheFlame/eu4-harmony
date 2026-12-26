//! Construct one owned command while the simulation owns the world.
use super::{post_session_command, tracking::CommandStorage, write, Block, CommandSubmission, CommandTicket, NativeCommand, Refused};
use crate::{conditions::Scope, country, fail, province_array, GResult, ScriptedControlName, Status, Tag, World};
use eu4_harmony_core_native::{
    containers, game_string, game_text,
    memory::Memory,
    objects::{
        campaign::globals::DECISIONS,
        world::{
            decision::{ALLOW, COMMAND_SCOPE, KEY, MOST, ORDER, POTENTIAL},
            scope::{COUNTRY, EXTRA, FIRST_CURSOR, PROVINCE, SECOND_CURSOR, SEED},
        },
        EventWindow, GameSession, PendingEvent,
    },
    points::{GameFunction, Point},
};
use std::sync::{Arc, Mutex};

const MAKE_OPTION: GameFunction<5> = GameFunction::at(0x6f2660);
const COMMAND_SIZE: usize = 0x140;

/// Strongly typed identifier of an open event question awaiting the player's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuestionId(i32);

impl QuestionId {
    pub const fn new(raw: i32) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> i32 {
        self.0
    }
}

/// The index in the definition, including options hidden from the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventOptionIndex(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventNumber(pub u32);

/// The signed seed captured when the decision row was built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecisionSeed(pub i32);

#[derive(Clone, Copy, PartialEq, Eq)]
struct ClaimKey {
    world: crate::NativeWorld,
    pending: QuestionId,
}

static CLAIMS: Mutex<Vec<Arc<ClaimKey>>> = Mutex::new(Vec::new());

/// Keep the claim on a tracked answer until its outcome is known. Only
/// execution or a successful native sender leaves it for pending removal.
#[must_use]
pub struct EventClaim(Option<Arc<ClaimKey>>);

impl EventClaim {
    /// Pending IDs belong to the world. Switching the country in view
    /// cannot make a second answer eligible before the first one executes.
    pub fn reserve(world: crate::NativeWorld, pending: QuestionId) -> Option<Self> {
        let key = ClaimKey { world, pending };
        let mut claims = CLAIMS.lock().unwrap();
        if claims.len() >= 10_000 || claims.iter().any(|c| **c == key) {
            return None;
        }
        let key = Arc::new(key);
        claims.push(key.clone());
        Some(Self(Some(key)))
    }

    /// The window closes even if the session refuses the answer.
    pub fn choose(self, m: &Memory, window: EventWindow, option: EventOptionIndex) -> GResult<()> {
        self.observe_choice(|| EventWindow::CHOOSE.call(m, [window.addr(), option.0 as usize]))
    }

    /// Run the window's manual or automatic sender. Only a matching local
    /// handler push transfers the claim to pending event removal.
    pub fn observe_choice(self, send: impl FnOnce() -> eu4_harmony_core_base::Result<usize>) -> GResult<()> {
        let pending = self.0.as_ref().expect("live claim").pending;
        super::tracking::observe_event_choice(self, pending, send)
    }

    /// Recheck the pending record after earlier player orders have reached
    /// the session. The window already chose the first visible option.
    pub fn expire(
        self,
        m: &Memory,
        ctx: &World,
        session: GameSession,
        event: eu4_harmony_core_native::objects::Event,
        option: EventOptionIndex,
    ) -> GResult<()> {
        let key = *self.0.as_deref().expect("live claim");
        let Some(actor) = ctx.player.acting().filter(|tag| tag.normal()) else { return Ok(()) };
        if key.world != ctx.world || key.pending.get() <= 0 {
            return Ok(());
        }
        let data = ctx.world.pending_events(m)?;
        if data == 0 {
            return Ok(());
        }
        for index in 0..containers::bounded(ctx.world.pending_event_count(m)?, 10000)? {
            let Some(record) = PendingEvent::from_addr(data + index * PendingEvent::SIZE) else { break };
            if record.id(m)? != key.pending.get() {
                continue;
            }
            let scope = record.scope(m)?;
            if scope == 0 || record.event(m)? != Some(event) || ctx.world.date(m)? <= record.deadline(m)? || scope_actor(m, ctx, scope)? != actor {
                return Ok(());
            }
            return self.choose_pending(m, session, record, option);
        }
        Ok(())
    }

    pub fn choose_pending(self, m: &Memory, session: GameSession, record: PendingEvent, option: EventOptionIndex) -> GResult<()> {
        let key = *self.0.as_deref().expect("live claim");
        let scope = record.scope(m)?;
        let Some(event) = record.event(m)? else { return fail(Status::Rejected, "missing question") };
        if scope == 0 || record.id(m)? != key.pending.get() {
            return fail(Status::Rejected, "question changed");
        }
        self.observe_choice(|| {
            let storage = CommandStorage::allocate(m, COMMAND_SIZE).map_err(|e| e.message)?;
            let raw = MAKE_OPTION.call(m, [storage.raw, event.addr(), scope, option.0 as usize, key.pending.get() as u32 as usize])?;
            let command = storage.constructed(raw).map_err(|e| e.message)?;
            super::tracking::choice_constructed(key.pending, Some(command.raw));
            command.post_untracked(session)
        })
    }

    pub(super) fn post_command(self, m: &Memory, session: GameSession, command: NativeCommand<'_>) -> GResult<PostedEventAnswer> {
        match post_session_command(m, session, command)? {
            CommandSubmission::Posted(ticket) => Ok(PostedEventAnswer { ticket, claim: self }),
            CommandSubmission::Refused | CommandSubmission::Unqueued => fail(Status::Rejected, "event answer was not queued"),
        }
    }

    pub fn posted(mut self) {
        self.0 = None;
    }
}

impl Drop for EventClaim {
    fn drop(&mut self) {
        if let Some(key) = &self.0 {
            // A late receipt must not release a new claim after a world reset.
            CLAIMS.lock().unwrap().retain(|c| !Arc::ptr_eq(c, key));
        }
    }
}

pub fn retire_event(world: crate::NativeWorld, pending: QuestionId) {
    CLAIMS.lock().unwrap().retain(|c| c.world != world || c.pending != pending);
}

pub(crate) fn clear_event_claims() {
    *CLAIMS.lock().unwrap() = Vec::new();
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(
            MAKE_OPTION,
            "48 89 4c 24 08 53 48 83 ec 20 48 8b d9 c7 41 08 65 01 00 00",
            "construct an event answer",
            5,
            None,
            Some(super::tracking::after_make_option),
        ),
        Point::keep(0x10bc4e3, "e8 78 61 63 ff 48 8b d8", "the event window constructs its answer"),
        Point::keep(0x10bc794, "e8 c7 5e 63 ff 48 8b d8", "the event window constructs its automatic answer"),
        Point::keep(0x10bc4bd, "b9 40 01 00 00", "event command size").uses(&[COMMAND_SIZE]),
        Point::keep(0x756d13, "41 bd 2c 00 00 00", "pending country offset").uses(&[COUNTRY]),
        Point::keep(0x756d27, "4a 8b 54 3d 18 bb 44 00 00 00 80 7a 4b 00", "pending scope and extra country").uses(&[PendingEvent::SCOPE, EXTRA]),
        Point::keep(0x756d48, "48 63 42 28", "pending province").uses(&[PROVINCE]),
        Point::keep(0x94635, "44 89 49 3c 44 89 49 40 44 89 49 38", "initialize both random cursors and the scope seed").uses(&[
            FIRST_CURSOR,
            SECOND_CURSOR,
            SEED,
        ]),
    ]
}

fn scope_actor(m: &Memory, ctx: &World, scope: usize) -> GResult<Tag> {
    let extra = Tag(m.u64(scope + EXTRA)?);
    if extra.valid() {
        return Ok(extra);
    }
    let tag = Tag(m.u64(scope + COUNTRY)?);
    if tag.valid() {
        return Ok(tag);
    }
    let id = m.i32(scope + PROVINCE)?;
    if id > 0 {
        if let Some(p) = province_array(m, ctx.world)?.get(id as usize) {
            return Ok(p.owner(m)?);
        }
    }
    fail(Status::NotFound, "event has no country")
}

fn decision_text(m: &Memory, ctx: &World, actor: Tag, name: &ScriptedControlName, seed: DecisionSeed) -> GResult<String> {
    name.validate()?;
    let key = game_text::to_utf8(name.as_bytes());
    if ctx.player.acting() != Some(actor) || !actor.normal() || key.is_empty() || key.contains('"') || game_text::from_str(&key) != name.as_bytes() {
        return fail(Status::InvalidArgument, "invalid decision or actor");
    }
    country(m, ctx, actor)?;
    let db = m.ptr(m.at(DECISIONS))?;
    if db != 0 {
        let begin = m.ptr(db + ORDER)?;
        for i in 0..containers::span(begin, m.ptr(db + ORDER + 8)?, 8, MOST)? {
            let definition = m.ptr(begin + 8 * i)?;
            if definition == 0 || game_string::read(m, definition + KEY)? != name.as_bytes() {
                continue;
            }
            let mut check = Scope::seeded(m, actor, 0, seed)?;
            if !check.holds(definition + ALLOW)? || !check.holds(definition + POTENTIAL)? {
                return fail(Status::Rejected, "decision conditions changed");
            }
            let scope = Block::new().tag("country", actor.letters()).word("scope_is_valid", "yes").word("seed", seed.0).word("random", seed.0);
            return Ok(write("execute_decision_command", Block::new().quoted("decision", key).block("scope", scope)));
        }
    }
    fail(Status::NotFound, "decision no longer exists")
}

impl<'m> NativeCommand<'m> {
    /// The sender at 0x488050 posts internally. Use the game's factory so
    /// the caller can track the original and destroy it on refused admission.
    pub fn execute_decision(m: &'m Memory, ctx: &World, actor: Tag, name: &ScriptedControlName, seed: DecisionSeed) -> Result<Self, Refused> {
        let command = Self::from_written(m, &decision_text(m, ctx, actor, name, seed)?)?;
        // A written scope has one random field. The row copy at 0xcf796
        // starts both cursors from the seed, even after tooltip evaluation.
        restore_cursors(m, command.raw + COMMAND_SCOPE, seed)?;
        Ok(command)
    }
}

pub(crate) fn restore_cursors(m: &Memory, scope: usize, seed: DecisionSeed) -> GResult<()> {
    for offset in [FIRST_CURSOR, SECOND_CURSOR] {
        m.write(scope + offset, &seed.0.to_le_bytes())?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub struct EventAnswer {
    pub actor: Tag,
    pub pending_id: QuestionId,
    pub event_id: EventNumber,
    pub seed: i32,
    pub option: EventOptionIndex,
}

#[must_use]
pub struct PostedEventAnswer {
    pub ticket: CommandTicket,
    pub claim: EventClaim,
}

impl EventAnswer {
    pub fn post(self, m: &Memory, ctx: &World, session: GameSession) -> GResult<PostedEventAnswer> {
        let command = self.construct(m, ctx)?;
        let Some(claim) = EventClaim::reserve(ctx.world, self.pending_id) else {
            return fail(Status::Rejected, "event already answered");
        };
        claim.post_command(m, session, command)
    }

    fn construct<'m>(self, m: &'m Memory, ctx: &World) -> GResult<NativeCommand<'m>> {
        let Self { actor, pending_id, option, event_id, seed } = self;
        if !actor.normal() || ctx.player.acting() != Some(actor) {
            return fail(Status::Rejected, "event actor changed");
        }
        let data = ctx.world.pending_events(m)?;
        if data != 0 {
            for index in 0..containers::bounded(ctx.world.pending_event_count(m)?, 10000)? {
                let Some(record) = PendingEvent::from_addr(data + index * PendingEvent::SIZE) else { break };
                if QuestionId::new(record.id(m)?) != pending_id {
                    continue;
                }
                let scope = record.scope(m)?;
                if scope == 0 || record.deadline(m)? < ctx.date || scope_actor(m, ctx, scope)? != actor {
                    return fail(Status::Rejected, "question expired or changed country");
                }
                // The command copy resets both cursors from this base seed.
                if m.i32(scope + SEED)? != seed {
                    return fail(Status::Rejected, "event scope seed changed");
                }
                let Some(event) = record.event(m)? else {
                    return fail(Status::Rejected, "event definition missing");
                };
                if EventNumber(event.number(m)?) != event_id {
                    return fail(Status::Rejected, "event definition changed");
                }
                // The window already evaluated option triggers. A second
                // evaluation can mutate trigger_switch and change the choice.
                if event.options().get(m, option.0 as usize, 256)?.is_none() {
                    return fail(Status::InvalidArgument, "no such event option");
                }
                let storage = CommandStorage::allocate(m, COMMAND_SIZE)?;
                let raw = MAKE_OPTION.call(m, [storage.raw, event.addr(), scope, option.0 as usize, pending_id.get() as u32 as usize])?;
                return storage.constructed(raw);
            }
        }
        retire_event(ctx.world, pending_id);
        fail(Status::NotFound, "question no longer pending")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{player::Player, Country, CountryTable, NativeWorld};
    use eu4_harmony_core_native::{
        game_heap,
        objects::{
            campaign::functions::{EVALUATE, SCOPE, SCOPE_DESTROY},
            world::scope,
            Event, EventOption, GameSession,
        },
        test_image::{Image, Object},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    const FRA: Tag = Tag(0x0100_0001_0041_5246);
    const HAB: Tag = Tag(0x0100_0002_0042_4148);

    fn context(world: &Object, countries: &Object) -> World {
        World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 7,
            player: Player::Plays(FRA),
            countries: CountryTable::from_addr(countries.at()).unwrap(),
        }
    }

    extern "C" fn discard(_: usize) -> usize {
        0
    }
    #[test]
    fn the_bound_signed_seed_replaces_both_random_cursors() {
        let image = Image::new();
        let m = image.memory();
        let scope = Object::new(scope::SIZE).i32(FIRST_CURSOR, 17).i32(SECOND_CURSOR, 23);
        restore_cursors(m, scope.at(), DecisionSeed(-42)).unwrap();
        for field in [FIRST_CURSOR, SECOND_CURSOR] {
            assert_eq!(m.i32(scope.at() + field).unwrap(), -42);
        }
    }
    #[test]
    fn a_decision_needs_the_exact_key_and_both_conditions_for_the_actor() {
        extern "C" fn scope(ptr: usize, tag: usize, _: usize, seed: usize) -> usize {
            unsafe {
                *(ptr as *mut usize) = tag;
                *((ptr + 8) as *mut usize) = seed;
            }
            ptr
        }
        extern "C" fn check(trigger: usize, scope: usize) -> usize {
            unsafe { usize::from(*(scope as *const u64) == FRA.0 && *((scope + 8) as *const usize) == 43 && *(trigger as *const u8) == 1) }
        }
        let image = Image::new();
        let country = Object::new(Country::TAG + 8).u64(Country::TAG, FRA.0);
        let countries = Object::new(16).u64(8, country.at() as u64);
        let world = Object::new(8);
        let ctx = context(&world, &countries);
        let def = Object::new(ALLOW + 8).string(KEY, "move_capital").u8(ALLOW, 1).u8(POTENTIAL, 1);
        let db = Object::new(64).vector(ORDER, &[def.at() as u64]);
        image
            .u64(DECISIONS, db.at() as u64)
            .function(SCOPE.rva(), scope as *const ())
            .function(SCOPE_DESTROY.rva(), discard as *const ())
            .function(EVALUATE.rva(), check as *const ());
        let text = |actor, key: &str| decision_text(image.memory(), &ctx, actor, &key.into(), DecisionSeed(43));
        assert_eq!(
            text(FRA, "move_capital").unwrap(),
            r#"execute_decision_command={ decision="move_capital" scope={ country="FRA" scope_is_valid=yes seed=43 random=43 } }"#
        );
        assert!(text(HAB, "move_capital").is_err());
        assert!(text(FRA, "move_capita").is_err());
        def.set(ALLOW, &[0]);
        assert!(text(FRA, "move_capital").is_err());
        def.set(ALLOW, &[1]);
        def.set(POTENTIAL, &[0]);
        assert!(text(FRA, "move_capital").is_err());
    }

    #[test]
    fn an_answer_uses_the_pending_scope_and_destroys_a_refused_command_once() {
        let _lock = super::super::tracking::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        static DESTROYED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn destroy(ptr: usize, free: usize) -> usize {
            if free == 1 {
                unsafe { drop(Box::from_raw(ptr as *mut [usize; COMMAND_SIZE / 8])) };
                DESTROYED.fetch_add(1, Ordering::SeqCst);
            }
            0
        }
        extern "C" fn make(size: usize) -> usize {
            if size != COMMAND_SIZE {
                return 0;
            }
            Box::into_raw(Box::new([0usize; COMMAND_SIZE / 8])) as usize
        }
        static FREED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn free(ptr: usize, _: usize) -> usize {
            unsafe { drop(Box::from_raw(ptr as *mut [usize; COMMAND_SIZE / 8])) };
            FREED.fetch_add(1, Ordering::SeqCst);
            0
        }
        extern "C" fn failed_constructor() -> usize {
            0
        }
        extern "C" fn construct(ptr: usize, event: usize, scope: usize, option: usize, id: usize) -> usize {
            let command = unsafe { &mut *(ptr as *mut [usize; COMMAND_SIZE / 8]) };
            command[..4].copy_from_slice(&[unsafe { *(event as *const usize) }, scope, option, id]);
            ptr
        }
        let image = Image::new();
        image.function(game_heap::NEW.rva(), make as *const ()).function(MAKE_OPTION.rva(), construct as *const ());
        let vtable = Object::new(8).u64(0, destroy as *const () as usize as u64);
        let hidden = Object::new(EventOption::TRIGGER + 8);
        let shown = Object::new(EventOption::TRIGGER + 8).u64(EventOption::TRIGGER, 1);
        let event =
            Object::new(Event::OPTIONS + 24).u32(Event::NUMBER, 42).u64(0, vtable.at() as u64).vector(Event::OPTIONS, &[hidden.at() as u64, shown.at() as u64]);
        let scope = Object::new(scope::SIZE).i32(SEED, -74).u64(COUNTRY, HAB.0).u64(EXTRA, FRA.0);
        let record = Object::new(PendingEvent::SIZE)
            .u64(PendingEvent::EVENT, event.at() as u64)
            .u64(PendingEvent::SCOPE, scope.at() as u64)
            .i32(PendingEvent::ID, 22)
            .i32(PendingEvent::DEADLINE, 7);
        let world =
            Object::new(NativeWorld::PENDING_EVENT_COUNT + 4).u64(NativeWorld::PENDING_EVENTS, record.at() as u64).i32(NativeWorld::PENDING_EVENT_COUNT, 1);
        let countries = Object::new(8);
        let ctx = context(&world, &countries);
        let m = image.memory();
        let answer =
            |id, option| EventAnswer { actor: FRA, pending_id: QuestionId::new(id), event_id: EventNumber(42), seed: -74, option: EventOptionIndex(option) };
        assert!(answer(21, 1).construct(m, &ctx).is_err());
        assert!(answer(22, 2).construct(m, &ctx).is_err());
        let stale = EventAnswer { seed: 74, ..answer(22, 1) };
        assert_eq!(stale.construct(m, &ctx).err().unwrap().message, "event scope seed changed");
        let mut changed = answer(22, 0);
        changed.event_id = EventNumber(43);
        assert!(changed.construct(m, &ctx).is_err());
        image.function(game_heap::DELETE.rva(), free as *const ()).function(MAKE_OPTION.rva(), failed_constructor as *const ());
        assert!(answer(22, 1).construct(m, &ctx).is_err());
        assert_eq!(FREED.load(Ordering::SeqCst), 1);
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 0);
        image.function(MAKE_OPTION.rva(), construct as *const ());
        let command = answer(22, 1).construct(m, &ctx).unwrap();
        assert_eq!(m.ptr(command.raw + 8).unwrap(), scope.at());
        assert_eq!(m.ptr(command.raw + 16).unwrap(), 1);
        assert_eq!(m.ptr(command.raw + 24).unwrap(), 22);
        let session = Object::new(0x60);
        assert_eq!(post_session_command(m, GameSession::from_addr(session.at()).unwrap(), command).unwrap(), CommandSubmission::Refused);
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 1);
        let session = GameSession::from_addr(session.at()).unwrap();
        // Even a trigger that would now be false must not run at selection.
        assert!(answer(22, 0).post(m, &ctx, session).is_err());
        assert_eq!(DESTROYED.load(Ordering::SeqCst), 2);
        let claim = EventClaim::reserve(ctx.world, QuestionId::new(22)).unwrap();
        claim.posted();
        assert!(answer(22, 1).post(m, &ctx, session).is_err());
        assert!(EventClaim::reserve(ctx.world, QuestionId::new(22)).is_none());
        world.set(NativeWorld::PENDING_EVENT_COUNT, &0i32.to_le_bytes());
        assert!(answer(22, 1).post(m, &ctx, session).is_err());
        EventClaim::reserve(ctx.world, QuestionId::new(22)).unwrap().posted();
        clear_event_claims();
        assert!(EventClaim::reserve(ctx.world, QuestionId::new(22)).is_some());
        world.set(NativeWorld::PENDING_EVENT_COUNT, &1i32.to_le_bytes());
        scope.set(EXTRA, &0u64.to_le_bytes());
        assert!(answer(22, 1).construct(m, &ctx).is_err());
        scope.set(COUNTRY, &FRA.0.to_le_bytes());
        record.set(PendingEvent::DEADLINE, &6i32.to_le_bytes());
        assert!(answer(22, 1).construct(m, &ctx).is_err());

        // A refused automatic answer releases both the native object and
        // its claim. Neither the deadline itself nor a stale actor may post.
        static AUTOMATIC: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn refuse(_: usize, raw: usize) -> usize {
            let command = unsafe { &*(raw as *const [usize; COMMAND_SIZE / 8]) };
            AUTOMATIC.store(command[2], Ordering::SeqCst);
            0
        }
        image.function(super::super::tracking::SESSION_POST_RAW.rva(), refuse as *const ());
        let expire = |index| {
            EventClaim::reserve(ctx.world, QuestionId::new(22)).unwrap().expire(
                m,
                &ctx,
                session,
                Event::from_addr(event.at()).unwrap(),
                EventOptionIndex(index),
            )
        };
        world.set(NativeWorld::DATE, &6i32.to_le_bytes());
        expire(1).unwrap();
        world.set(NativeWorld::DATE, &7i32.to_le_bytes());
        scope.set(COUNTRY, &HAB.0.to_le_bytes());
        expire(1).unwrap();
        assert_eq!(AUTOMATIC.load(Ordering::SeqCst), 0);
        scope.set(COUNTRY, &FRA.0.to_le_bytes());
        let before = DESTROYED.load(Ordering::SeqCst);
        for index in [1, u32::MAX] {
            assert!(expire(index).is_err());
            assert_eq!(AUTOMATIC.load(Ordering::SeqCst), index as usize);
        }
        assert_eq!(DESTROYED.load(Ordering::SeqCst), before + 2);

        // An accepted pending choice records the constructed command before
        // session admission so observe_event_choice sees the local push.
        extern "C" fn accept(session: usize, raw: usize) -> usize {
            assert!(super::super::tracking::simulate_local_push(session, raw));
            unsafe { drop(Box::from_raw(raw as *mut [usize; COMMAND_SIZE / 8])) };
            1
        }
        let handler = Object::new(0x130).u64(0, super::super::tracking::LOCAL_HANDLER_VTABLE as u64);
        let accepted_session = Object::new(0x60).u64(0x58, handler.at() as u64);
        image.function(super::super::tracking::SESSION_POST_RAW.rva(), accept as *const ());
        record.set(PendingEvent::DEADLINE, &7i32.to_le_bytes());
        EventClaim::reserve(ctx.world, QuestionId::new(22))
            .unwrap()
            .choose_pending(m, GameSession::from_addr(accepted_session.at()).unwrap(), PendingEvent::from_addr(record.at()).unwrap(), EventOptionIndex(1))
            .unwrap();
        assert!(EventClaim::reserve(ctx.world, QuestionId::new(22)).is_none());
        clear_event_claims();
    }
}
