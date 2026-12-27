//! A question is open to the simulation even while its GUI is waiting.
//! Never hold the registry across game code or a call into the executor.
use super::{
    construct, controls,
    evaluate::{evaluate, EvaluatedEvent},
    owner,
    panels::{self, HostWindowId},
    pinned::PinnedEventScope,
    Item, Owner, QUEUE,
};
use crate::drawing::{actions, WORLD_EXECUTOR};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, hooked_memory,
    memory::Memory,
    objects::{
        campaign::{classes::MAP_MANAGER, globals::WORLD},
        world::scope,
        EventWindow, GameSession, InGameIdler, PendingEvent, World,
    },
    points::{GameFunction, Point},
};
use eu4_harmony_core_world::{
    self as game,
    commands::{before_untracked_post, EventClaim, EventOptionIndex, QuestionId},
};
use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

const SIZE: usize = 0x3e8;
pub(in crate::drawing) const MAKE: GameFunction<5> = GameFunction::at(0x10b9a50);
const MAX_OPEN: usize = 4096;
const MAX_PENDING: usize = 10000;
const REOPEN_PENDING: GameFunction<1> = GameFunction::at(0x756cd0);
static PENDING_REOPEN_WORLD: AtomicUsize = AtomicUsize::new(0);

fn can_defer_reopen_to_sim(m: &Memory, world: usize) -> bool {
    world != 0
        && m.i32(world + World::MULTIPLAYER) == Ok(0)
        && m.ptr(world + World::MAP_MANAGER).is_ok_and(|i| i != 0 && m.u8(i + InGameIdler::MULTIPLAYER) == Ok(0))
}

// Interface construction (`0x81af10`, both `on_startup` `0x76db10` and save
// reopen `0x756cd0`) precedes installation of the session context on `sim_tid`.
// Hold pending questions until `bootstrap` installs the context so every
// player question enters `OPEN` and builds through `gui_queue`.
pub(in crate::drawing) fn defer_until_bootstrap(m: &Memory, world: usize) -> bool {
    if !crate::drawing::on_sim()
        && panels::ordered_mode()
        && WORLD_EXECUTOR.active_context().is_none_or(|ctx| ctx.session != crate::drawing::sim_loop::expected_session_id())
        && can_defer_reopen_to_sim(m, world)
    {
        PENDING_REOPEN_WORLD.store(world, Ordering::Release);
        return true;
    }
    false
}

pub(in crate::drawing) fn take_pending_reopen(world: usize) -> bool {
    world != 0 && PENDING_REOPEN_WORLD.compare_exchange(world, 0, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

pub(in crate::drawing) fn reopen_pending_on_sim(m: &Memory, world: usize) {
    if world != 0 && crate::drawing::on_sim() && panels::uses_ordered_inputs() {
        let _ = PENDING_REOPEN_WORLD.compare_exchange(world, 0, Ordering::AcqRel, Ordering::Acquire);
        let _ = REOPEN_PENDING.call(m, [world]);
        crate::drawing::wake_main_loop();
    }
}

replace_hook! {
    REOPEN_HOOK(ctx) => {
        if !crate::drawing::on_sim() && panels::ordered_mode() {
            let world = ctx.rcx;
            let m = hooked_memory();
            if can_defer_reopen_to_sim(&m, world) {
                PENDING_REOPEN_WORLD.store(world, Ordering::Release);
                return Replace::Return;
            }
        }
        Replace::Original
    }
}

pub(in crate::drawing) fn flush_pending_reopen(m: &Memory, world: usize) {
    if crate::drawing::on_sim() && panels::uses_ordered_inputs() && take_pending_reopen(world) {
        let _ = REOPEN_PENDING.call(m, [world]);
        crate::drawing::wake_main_loop();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    event: usize,
    country: i16,
}
fn identity(m: &Memory, event: usize, scope: usize) -> Result<Identity> {
    if scope == 0 {
        return Err("missing question scope".into());
    }
    let offset = if m.u8(scope + scope::OVERRIDE_VALID)? == 0 { scope::COUNTRY } else { scope::EXTRA };
    Ok(Identity { event, country: (m.u64(scope + offset)? >> 32) as i16 })
}

struct Question {
    owner: Owner,
    identity: Identity,
    pending: QuestionId,
    first: EventOptionIndex,
}
struct Entry {
    question: Arc<Question>,
    host: Option<HostWindowId>,
}
struct Registry(Mutex<Vec<Entry>>);
static OPEN: Registry = Registry(Mutex::new(Vec::new()));

impl Registry {
    fn register(&self, question: Question) -> Result<Registration<'_>> {
        let mut entries = self.0.lock().unwrap();
        if entries.len() >= MAX_OPEN {
            return Err("too many open questions".into());
        }
        let question = Arc::new(question);
        entries.push(Entry { question: question.clone(), host: None });
        Ok(Registration { registry: self, question })
    }

    fn waiting(&self, key: Owner) -> bool {
        self.0.lock().unwrap().iter().any(|e| e.question.owner == key && e.host.is_none() && e.question.pending.get() != 0)
    }

    fn contains(&self, key: Owner, identity: Identity) -> bool {
        self.0.lock().unwrap().iter().any(|e| e.question.owner == key && e.question.identity == identity)
    }

    pub(in crate::drawing) fn retire(&self, host: HostWindowId) {
        self.0.lock().unwrap().retain(|e| e.host != Some(host));
    }

    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

// Pointer identity distinguishes duplicate questions and late drops across resets.
struct Registration<'a> {
    registry: &'a Registry,
    question: Arc<Question>,
}
impl Registration<'_> {
    fn bind(&self, host: HostWindowId) {
        if let Some(entry) = self.registry.0.lock().unwrap().iter_mut().find(|e| Arc::ptr_eq(&e.question, &self.question)) {
            entry.host = Some(host);
        }
    }
}
impl Drop for Registration<'_> {
    fn drop(&mut self) {
        self.registry.0.lock().unwrap().retain(|e| e.host.is_some() || !Arc::ptr_eq(&e.question, &self.question));
    }
}
pub(in crate::drawing) fn waiting() -> bool {
    owner().is_some_and(|key| OPEN.waiting(key))
}
pub fn unhosted_questions() -> Vec<QuestionId> {
    question_ids(|e| e.host.is_none())
}

pub fn open_questions() -> Vec<QuestionId> {
    question_ids(|_| true)
}

fn question_ids(include: impl Fn(&Entry) -> bool) -> Vec<QuestionId> {
    let Some(key) = owner() else { return Vec::new() };
    let mut ids: Vec<_> = OPEN.0.lock().unwrap().iter().filter(|e| e.question.owner == key && include(e)).map(|e| e.question.pending).collect();
    ids.retain(|&id| id.get() > 0 && !actions::is_question_retired(key.incarnation, id));
    ids
}

pub fn retire_question(id: QuestionId) {
    if let Some(key) = owner() {
        OPEN.0.lock().unwrap().retain(|e| e.question.owner != key || e.question.pending != id);
        actions::mark_question_retired(key.incarnation, id);
        crate::drawing::wake_main_loop();
    }
}

pub(in crate::drawing) fn retire_hosted(host: HostWindowId) {
    OPEN.retire(host);
}

pub(in crate::drawing) fn register_hosted(m: &Memory, host: HostWindowId, event: usize, scope: usize, pending: QuestionId, first: EventOptionIndex) {
    if ACTIVE_QUEUED_EVENT.get().is_some_and(|active| active.at == host.addr()) {
        return;
    }
    let Some(key) = owner() else { return };
    let Ok(from_scope) = m.ptr(scope + scope::FROM) else { return };
    let Ok(identity) = identity(m, event, from_scope) else { return };
    let mut entries = OPEN.0.lock().unwrap();
    if entries.iter().any(|e| e.host == Some(host)) || entries.len() >= MAX_OPEN {
        return;
    }
    entries.push(Entry { question: Arc::new(Question { owner: key, identity, pending, first }), host: Some(host) });
}

pub(super) fn clear() {
    PENDING_REOPEN_WORLD.store(0, Ordering::Release);
    OPEN.clear();
}

pub(super) struct Window {
    event: usize,
    scope: PinnedEventScope,
    pending: u32,
    open: Option<(Registration<'static>, Arc<EvaluatedEvent>)>,
}

pub(super) fn queue(m: &Memory, event: usize, scope: PinnedEventScope, pending: u32, opens_window: bool) -> Result<()> {
    let key = owner().ok_or("missing question owner")?;
    let open = if opens_window {
        let ptr = scope.scope_ptr();
        let identity = identity(m, event, m.ptr(ptr + scope::FROM)?)?;
        let data = Arc::new(evaluate(m, event, ptr)?);
        let registration = OPEN.register(Question {
            owner: key,
            identity,
            pending: QuestionId::new(pending as i32),
            first: EventOptionIndex(data.first_visible_option as u32),
        })?;
        Some((registration, data))
    } else {
        None
    };
    let item = Item::Event(Window { event, scope, pending, open });
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).mandatory(key, item);
    Ok(())
}

#[derive(Clone, Copy)]
struct Active {
    at: usize,
    idler: usize,
    open: bool,
}
thread_local! {
    static ACTIVE_QUEUED_EVENT: Cell<Option<Active>> = const { Cell::new(None) };
}
struct Guard(Option<Active>);
impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE_QUEUED_EVENT.set(self.0);
    }
}
impl Window {
    pub(super) fn show(self, m: &Memory, idler: usize) -> Result<()> {
        if let Some((registration, _)) = &self.open {
            let q = &registration.question;
            if actions::is_question_retired(q.owner.incarnation, q.pending) || !OPEN.0.lock().unwrap().iter().any(|e| Arc::ptr_eq(&e.question, q)) {
                return Ok(());
            }
        }
        let ptr = self.scope.scope_ptr();
        construct(
            m,
            idler,
            SIZE,
            |at| {
                let _guard = Guard(ACTIVE_QUEUED_EVENT.replace(Some(Active { at, idler, open: self.open.is_some() })));
                let make = || MAKE.call(m, [at, idler, self.event, ptr, self.pending as usize]);
                if let Some((_, data)) = &self.open {
                    controls::building(at, data.clone(), make)
                } else {
                    make()
                }
            },
            |at| {
                if let Some((registered, _)) = &self.open {
                    registered.bind(HostWindowId::from_addr(at));
                    controls::retain_scope(at, self.scope);
                }
                Ok(())
            },
        )
    }
}

pub(in crate::drawing) use controls::{capture_destinations, destination_tip};

pub(in crate::drawing) fn expire(m: &Memory, world_addr: usize, session: GameSession) -> Result<()> {
    let Some(key) = owner() else { return Ok(()) };
    if OPEN.0.lock().unwrap().is_empty() {
        return Ok(());
    }
    let Some(world) = World::from_addr(world_addr) else { return Ok(()) };
    let data = world.pending_events(m)?;
    if data == 0 {
        return Ok(());
    }
    let today = world.date(m)?;
    let mut due = Vec::new();
    for index in 0..containers::bounded(world.pending_event_count(m)?, MAX_PENDING)? {
        let Some(record) = PendingEvent::from_addr(data + index * PendingEvent::SIZE) else { break };
        if today <= record.deadline(m)? {
            continue;
        }
        let pending = QuestionId::new(record.id(m)?);
        if pending.get() <= 0 {
            continue;
        }
        let Some(event) = record.event(m)? else { continue };
        if let Some(entry) =
            OPEN.0.lock().unwrap().iter().find(|e| e.question.owner == key && e.question.pending == pending && e.question.identity.event == event.addr())
        {
            due.push((entry.question.clone(), event));
        }
    }
    for (question, event) in due {
        if !before_untracked_post(m) || owner() != Some(key) || !WORLD_EXECUTOR.ordered_inputs_drained() {
            break;
        }
        if actions::is_question_retired(key.incarnation, question.pending) || !OPEN.0.lock().unwrap().iter().any(|e| Arc::ptr_eq(&question, &e.question)) {
            continue;
        }
        let ctx = game::world_context(m).map_err(|e| e.message)?;
        if ctx.world != world {
            break;
        }
        if let Some(claim) = EventClaim::reserve(world, question.pending) {
            claim.expire(m, &ctx, session, event, question.first).map_err(|e| e.message)?;
        }
    }
    Ok(())
}

replace_hook! {
    QUERY(ctx) => {
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        ctx.rax = usize::from(owner().is_some_and(|key| {
            identity(&hooked_memory(), ctx.rdx, ctx.r8).is_ok_and(|id| OPEN.contains(key, id))
        }));
        Replace::Return
    }
}

mid_hook! {
    BUILD(ctx) -> Open = 0x10b9f06, Closed = 0x10b9ffd, Native = 0x10b9ef2 => {
        if let Some(active) = ACTIVE_QUEUED_EVENT.get().filter(|a| a.at == ctx.rbx) {
            ctx.rdi = active.idler;
            return if active.open { Exit::Open } else { Exit::Closed };
        }
        let m = hooked_memory();
        ctx.rdi = m.ptr(m.at(WORLD)).unwrap_or_default();
        Exit::Native
    }
}

mid_hook! {
    DESTROY(ctx) -> Skip = 0x10ba07b, Native = 0x10ba063 => {
        if panels::uses_ordered_inputs() {
            OPEN.retire(HostWindowId::from_addr(ctx.rdi));
            controls::retire(ctx.rdi);
            // Rejoin at the instruction that loads the GUI window into RCX.
            return Exit::Skip;
        }
        let m = hooked_memory();
        ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
        Exit::Native
    }
}

mid_hook! {
    UPDATE(ctx) -> Native = 0x10bbf4f, Done = 0x10bc1e8 => {
        if panels::uses_ordered_inputs() && panels::on_gui_thread() {
            return Exit::Done;
        }
        let m = hooked_memory();
        ctx.rbx = m.ptr(m.at(WORLD)).unwrap_or_default();
        Exit::Native
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(REOPEN_PENDING, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "reopen save-loaded pending questions on simulation", &REOPEN_HOOK),
        Point::keep(0x81d8b7, "e8 14 94 f3 ff", "map manager reopens save-loaded pending questions"),
        Point::method(MAP_MANAGER, 0x300, 0x82b190, "query an open question"),
        Point::replace_hook(0x82b190, "48 8b 89 98 04 00 00 4d 8b d0 4c 8b ca", "check queued and displayed questions", &QUERY),
        Point::keep(0x82b1a2, "41 bb 2c 00 00 00", "question country index").uses(&[scope::COUNTRY]),
        Point::keep(0x82b1c0, "48 8b 50 18 b8 44 00 00 00 80 7a 4b 00 49 0f 44 c3 41 80 7a 4b 00", "question country override").uses(&[
            scope::FROM,
            scope::EXTRA,
            scope::OVERRIDE_VALID,
        ]),
        Point::keep(0x828c30, "b9 e8 03 00 00 e8 9a a6 20 01", "event window size").uses(&[SIZE]),
        Point::keep(0x828c4f, "e8 fc 0d 89 00", "construct an event window"),
        Point::mid_hook(0x10b9eeb, "48 8b 3d 86 5f 28 01", "apply the queued window state", &BUILD).uses(&[WORLD]),
        Point::keep(0x10b9f06, "c6 83 24 01 00 00 01 48 8b cb e8 8b 02 00 00", "open the event window and build its controls").uses(&[EventWindow::OPEN]),
        Point::mid_hook(0x10ba05c, "48 8b 05 15 5e 28 01", "retire the displayed question", &DESTROY).uses(&[WORLD]),
        Point::keep(0x10ba07b, "48 8b 4f 38", "read the event window before destroying its GUI").uses(&[controls::GUI_WINDOW]),
        Point::mid_hook(0x10bbf48, "48 8b 1d 29 3f 28 01", "leave question deadlines to simulation", &UPDATE).uses(&[WORLD]),
        Point::keep(0x10bc1e8, "0f b6 86 24 01 00 00", "return the event window state").uses(&[EventWindow::OPEN]),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::{Queue, SessionId, WorldIncarnation};
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn only_an_undelivered_open_question_holds_the_day() {
        use crate::drawing::gui_queue;
        use game::Tag;
        use panels::Viewer;
        let _guard = panels::test_publication_lock();
        WORLD_EXECUTOR.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let key = owner().unwrap();
        let add = |pending, visible: bool| {
            let open = visible.then(|| {
                let registration = OPEN
                    .register(Question {
                        owner: key,
                        identity: Identity { event: 7, country: 1 },
                        pending: QuestionId::new(pending),
                        first: EventOptionIndex(u32::MAX),
                    })
                    .unwrap();
                let data = EvaluatedEvent {
                    number: 7,
                    has_window_goto: false,
                    title: Vec::new(),
                    picture_candidates: Box::new([]),
                    description: Vec::new(),
                    window_goto: None,
                    options: Box::new([]),
                    first_visible_option: -1,
                };
                (registration, Arc::new(data))
            });
            // No native code consumes this scope or owns any of its fields.
            let scope = unsafe { PinnedEventScope::new_pinned(|_| {}, |_| {}) };
            gui_queue::enqueue(Item::Event(Window { event: 7, scope, pending: pending as u32, open }));
        };
        add(3, false);
        add(0, true);
        assert!(!crate::drawing::has_deferred_events());
        for _ in 0..gui_queue::MAX_GUI_QUEUE_ITEMS {
            gui_queue::enqueue(Item::PostSave(1));
        }
        add(4, true);
        assert_eq!(unhosted_questions(), [QuestionId::new(4)]);
        assert!(crate::drawing::has_deferred_events());
        let batch = QUEUE.lock().unwrap().take();
        assert!(crate::drawing::has_deferred_events());
        batch.deliver(owner, |_, item| {
            if let Item::Event(Window { open: Some((registration, _)), pending, .. }) = item {
                registration.bind(HostWindowId::from_addr(1 + pending as usize));
            }
        });
        assert!(!crate::drawing::has_deferred_events());
        assert!(unhosted_questions().is_empty());
        add(5, true);
        assert_eq!(open_questions(), [QuestionId::new(4), QuestionId::new(5)]);
        retire_question(QuestionId::new(4));
        assert_eq!(open_questions(), [QuestionId::new(5)]);
        assert!(actions::is_question_retired(key.incarnation, QuestionId::new(4)));
        assert!(crate::drawing::has_deferred_events());
        retire_question(QuestionId::new(5));
        assert!(!crate::drawing::has_deferred_events());
        assert!(unhosted_questions().is_empty());
        gui_queue::clear();
        assert!(!crate::drawing::has_deferred_events());
        assert!(OPEN.0.lock().unwrap().is_empty());
    }

    #[test]
    fn registration_spans_delivery_and_retires_each_copy_independently() {
        let registry = Registry(Mutex::new(Vec::new()));
        let owner = Owner { session: SessionId::FIRST, incarnation: WorldIncarnation::new(1) };
        let identity = Identity { event: 9, country: -2 };
        let make = |pending| registry.register(Question { owner, identity, pending: QuestionId::new(pending), first: EventOptionIndex(3) }).unwrap();
        let host = HostWindowId::from_addr(5);
        let mut queue = Queue(VecDeque::new());
        queue.push(Some(owner), Some(make(4)));
        assert!(registry.contains(owner, identity));
        assert!(!registry.contains(owner, Identity { country: 1, ..identity }));
        assert!(registry.waiting(owner));
        assert!(!registry.waiting(Owner { session: owner.session.next(), ..owner }));
        let batch = queue.take();
        assert!(registry.waiting(owner));
        batch.deliver(|| Some(owner), |_, item| item.unwrap().bind(host));
        assert!(registry.contains(owner, identity));
        assert!(!registry.waiting(owner));
        drop(make(4));
        assert!(registry.contains(owner, identity));
        registry.retire(host);
        assert!(!registry.contains(owner, identity));
        queue.push(Some(owner), None);
        assert!(!registry.waiting(owner));
        queue.push(Some(owner), Some(make(0)));
        assert!(!registry.waiting(owner));
        queue.push(Some(owner), Some(make(7)));
        assert!(registry.waiting(owner));
        drop(queue.take());
        assert!(!registry.waiting(owner));
        assert!(!registry.contains(owner, identity));
        let old = make(7);
        make(8).bind(host);
        registry.clear();
        assert!(!registry.contains(owner, identity));
        let new = make(7);
        drop(old);
        assert!(registry.waiting(owner));
        drop(new);
        assert!(!registry.waiting(owner));
    }
}
