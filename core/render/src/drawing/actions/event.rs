//! An event window owns both its pending question number and a private scope. A second
//! window for the same event must not supply either one. Capture the option
//! index where the game adds its answer button. The index counts even
//! options the game left out of the list.
use super::{
    panels::{self, world_executor, BindingLifetime, WindowHoldId},
    Binding, BoundAction, DisplayedObjectId, HostWindowId, Receiver, Refusal, Target,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooked_memory,
    hooks::Call,
    memory::Memory,
    objects::{application::globals::SETTINGS, campaign::Tag, world::scope::SEED, Event, EventWindow, GuiWindow, PendingEvent, World},
    points::{GameFunction, Point},
};

use eu4_harmony_core_world::commands::{before_untracked_post, retire_event, EventClaim, EventNumber, EventOptionIndex, QuestionId};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{LazyLock, Mutex},
};

const SCOPE_VTABLE: usize = 0x1c38158;
const AUTO_PAUSE: usize = 0x256;

const BUTTONS: usize = 0x208;
const BUTTON: usize = 0x118;
pub(in crate::drawing) const OPTION_INDEX: usize = 0x120;
const APPEND: usize = 0x10bb826;
const CLOSE: GameFunction<1> = GameFunction::at(0x10b9a20);
const MAX_WINDOWS: usize = 4096;
const _: () = assert!(MAX_WINDOWS + panels::MAX_ORDERED_INPUTS + panels::MAX_INPUT_BATCH_PREFIX <= panels::MAX_WINDOW_HOLDS);
const MAX_OPTIONS: u32 = 256;

// Remote answers also need retirement with the drawing speed-up disabled.
pub(crate) fn event_retirement_point() -> Point {
    Point::observe(0x7570b0, "40 55 41 56 48 83 ec 38 4c 63 81 ac 1e 00 00", "retire an answered event", 2, Some(removed), None)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(
            0x7e0a20,
            "48 89 54 24 10 48 83 ec 28 48 8b 01 4c 8b c2",
            "register a window holding the game paused",
            2,
            Some(native_pause_registered),
            None,
        ),
        Point::observe(
            crate::drawing::gui_queue::events::MAKE,
            "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08",
            "reserve an event pause before building its GUI",
            5,
            Some(construct),
            Some(constructed),
        ),
        Point::keep(0x10b9fe1, "48 8b 0d 00 1e 37 01 80 b9 56 02 00 00 00 74 0c", "pause on events setting").uses(&[SETTINGS, AUTO_PAUSE]),
        Point::mid_hook(0x10b9ff1, "48 8b d3 48 8b c8", "use only one pause owner for an event", &REGISTER),
        Point::keep(0x10b9ffd, "48 8b c3 4c 8d 9c 24 10 01 00 00", "event window constructor epilogue"),
        Point::keep(0x10b9ff7, "e8 24 6a 72 ff 90", "native event pause registration"),
        Point::mid_hook(0x10ba07f, "48 85 c9 74 09", "remove only native event pauses from the native list", &UNREGISTER),
        Point::keep(0x10ba084, "48 8b 01 ff 90 30 01 00 00 48 8b 05 e4 5d 28 01", "tear down the GUI before native pause removal").uses(&[GuiWindow::KILL]),
        Point::keep(0x10ba0bb, "4c 8d 35 36 e9 bf 00", "event window destructor cleanup after pause removal"),
        Point::keep(0x10ba0b6, "e8 d5 ff 0e ff", "native event pause removal"),
        Point::keep(0xcf6c6, "48 8d 05 8b 8a b6 01 48 89 01", "event scope copy vtable").uses(&[SCOPE_VTABLE]),
        Point::observe(0x10ba1a0, "40 55 53 56 57 41 54 41 55 41 56 41 57", "build event options", 1, Some(retire), None),
        Point::observe(0x10ba030, "48 89 5c 24 10 48 89 6c 24 18", "destroy an event window", 2, Some(destroy), None),
        Point::keep(0x10bb724, "8b 95 20 01 00 00", "event option index in button name").uses(&[OPTION_INDEX]),
        Point::keep(0x10bb8ad, "ff 85 20 01 00 00", "next event option after an answer button").uses(&[OPTION_INDEX]),
        Point::keep(0x10bb8c8, "ff 85 20 01 00 00", "next event option after a hidden answer").uses(&[OPTION_INDEX]),
        Point::keep(0x10bb74c, "49 8b 4f 48 8b 51 14", "event number in button name").uses(&[EventWindow::EVENT, Event::NUMBER]),
        Point::mid_hook(0x10bb81f, "49 8d 8f 08 02 00 00", "bind an event answer", &BIND).uses(&[BUTTONS]),
        Point::keep(APPEND, "48 8d 95 18 01 00 00 e8 ee 38 02 ff", "add the event option button").uses(&[BUTTON]),
        Point::replace_hook(0x10bc220, "40 57 48 83 ec 40 80 b9 24 01 00 00 00", "click an event option", &CLICK).uses(&[EventWindow::OPEN]),
        Point::keep(0x10bc2b9, "e9 12 00 00 00", "send a selected event option"),
        Point::keep(0x10bbffb, "41 8b 40 20 39 83 d0 1d 00 00 0f 8e dd 01 00 00", "last day to answer a pending event")
            .uses(&[PendingEvent::DEADLINE, World::DATE]),
        Point::replace_hook(0x10bc580, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56", "automatic answer to an expired event", &AUTO),
        Point::observe(CLOSE, "c6 81 24 01 00 00 00", "dismiss an event window", 1, Some(closed), None).uses(&[EventWindow::OPEN]),
    ]
}

struct Answers {
    window_lifetime: BindingLifetime,
    pending: QuestionId,
    actor: Tag,
    retired: bool,
    first_option: Option<EventOptionIndex>,
    buttons: BTreeMap<DisplayedObjectId, Receiver>,
}

static WINDOWS: Mutex<BTreeMap<HostWindowId, Answers>> = Mutex::new(BTreeMap::new());

// Option rebuilds discard the buttons, but the question stays retired.
struct RetiredQuestions {
    incarnation: panels::WorldIncarnation,
    ids: VecDeque<QuestionId>,
}

impl RetiredQuestions {
    fn for_world(&mut self, incarnation: panels::WorldIncarnation) -> &mut VecDeque<QuestionId> {
        if self.incarnation != incarnation {
            self.ids.clear();
            self.incarnation = incarnation;
        }
        &mut self.ids
    }
}

static RETIRED_QUESTIONS: Mutex<RetiredQuestions> = Mutex::new(RetiredQuestions { incarnation: panels::WorldIncarnation::new(0), ids: VecDeque::new() });

pub(in crate::drawing) fn is_question_retired(incarnation: panels::WorldIncarnation, pending: QuestionId) -> bool {
    RETIRED_QUESTIONS.lock().unwrap().for_world(incarnation).contains(&pending)
}

// On the ordered path, the setting check can bypass REGISTER altogether.
// Remember native registrations across a change of mode.
#[derive(Default)]
struct Holds {
    windows: BTreeMap<HostWindowId, WindowHoldId>,
    natively_registered: BTreeSet<HostWindowId>,
    deferred_native_removals: BTreeSet<HostWindowId>,
    releases: VecDeque<WindowHoldId>,
}

static HOLDS: LazyLock<Mutex<Holds>> = LazyLock::new(|| Mutex::new(Holds::default()));

impl Holds {
    fn prune_releases(&mut self) -> u64 {
        let cleared = world_executor().cleared_window_hold_watermark();
        self.releases.retain(|id| id.get() > cleared);
        cleared
    }

    fn reserve(&mut self, window: HostWindowId) {
        self.prune_releases();
        if self.windows.contains_key(&window) || self.natively_registered.contains(&window) {
            return;
        }
        if self.windows.len() >= MAX_WINDOWS {
            return;
        }
        if let Some(id) = super::time::reserve() {
            self.windows.insert(window, id);
            return;
        }
        while let Some(old) = self.releases.pop_front() {
            if let Some(id) = super::time::replace(old) {
                self.windows.insert(window, id);
                return;
            }
        }
    }

    fn register_native(&mut self, window: HostWindowId, ordered: bool) -> bool {
        if ordered {
            self.reserve(window);
            if !self.windows.contains_key(&window) {
                log_once!("drawing: event window hold unavailable");
            }
            return false;
        }
        if self.natively_registered.contains(&window) {
            self.deferred_native_removals.remove(&window);
            return true;
        }
        let pending_after_cancel = self.deferred_native_removals.len() - usize::from(self.deferred_native_removals.contains(&window));
        if self.natively_registered.len() + pending_after_cancel >= MAX_WINDOWS {
            log_once!("drawing: native event window pause tracking saturated");
            return false;
        }
        self.deferred_native_removals.remove(&window);
        self.natively_registered.insert(window);
        true
    }

    fn remove_native(&mut self, window: HostWindowId, ordered: bool, owns_world: bool) -> bool {
        self.close(window);
        // Both paths through 0x10ba030 reach this site. Always retire the
        // address, even when this pass cannot touch the native list.
        let registered = self.natively_registered.remove(&window);
        if !ordered || (registered && owns_world) {
            self.deferred_native_removals.remove(&window);
            return true;
        }
        if registered {
            self.deferred_native_removals.insert(window);
        }
        false
    }

    fn abort(&mut self, window: HostWindowId) {
        if let Some(id) = self.windows.remove(&window) {
            super::time::cancel(id);
        }
    }

    fn close(&mut self, window: HostWindowId) {
        let cleared = self.prune_releases();
        if let Some(id) = self.windows.remove(&window).filter(|id| id.get() > cleared) {
            self.releases.push_back(id);
            self.send_releases();
        }
    }

    fn flush(&mut self) {
        self.prune_releases();
        self.send_releases();
    }

    fn send_releases(&mut self) {
        while let Some(&id) = self.releases.front() {
            match super::time::release(id) {
                Ok(()) => {}
                Err(Refusal::Full) => break,
                Err(_) => super::time::cancel(id),
            }
            self.releases.pop_front();
        }
    }
}

// Multiplayer and initial construction can have no single-player context.
// A missing publication alone never grants access to the native pause list.
fn ordered_events() -> bool {
    panels::uses_ordered_inputs()
}

fn native_pause_registered(call: &mut Call) {
    HOLDS.lock().unwrap().deferred_native_removals.remove(&HostWindowId::from_addr(call.arg(1)));
}

fn construct(call: &mut Call) {
    WINDOWS.lock().unwrap().remove(&HostWindowId::from_addr(call.arg(0)));
    if !panels::on_gui_thread() || !ordered_events() {
        return;
    }
    let m = call.memory();
    if m.ptr(m.at(SETTINGS)).is_ok_and(|settings| settings != 0 && m.u8(settings + AUTO_PAUSE).is_ok_and(|enabled| enabled != 0)) {
        call.set_state(1);
        HOLDS.lock().unwrap().reserve(HostWindowId::from_addr(call.arg(0)));
    }
}

fn constructed(call: &mut Call) {
    let address = HostWindowId::from_addr(call.arg(0));
    let m = call.memory();
    if call.result() != Some(address.addr()) || EventWindow::from_addr(address.addr()).is_none_or(|w| w.open(&m) != Ok(true)) {
        if call.state() != 0 {
            HOLDS.lock().unwrap().abort(address);
        }
        WINDOWS.lock().unwrap().remove(&address);
    } else if panels::on_gui_thread() && ordered_events() {
        // A question without visible options has no button to bind. It
        // still owns a pause and must close on automatic retirement.
        let pending = QuestionId::new(call.arg(4) as i32);
        let mut first = EventOptionIndex(u32::MAX);
        if let Some(root) = panels::ordered_root() {
            let mut windows = WINDOWS.lock().unwrap();
            if let Some(answers) = windows.get(&address) {
                first = answers.first_option.unwrap_or(EventOptionIndex(u32::MAX));
            } else if pending.get() > 0 && windows.len() < MAX_WINDOWS {
                windows.insert(
                    address,
                    Answers {
                        window_lifetime: world_executor().next_binding_lifetime(),
                        pending,
                        actor: root.viewer.seen_as(),
                        retired: is_question_retired(root.incarnation, pending),
                        first_option: None,
                        buttons: BTreeMap::new(),
                    },
                );
            }
        }
        if let Some(window) = EventWindow::from_addr(address.addr()) {
            crate::drawing::gui_queue::events::register_hosted(&m, address, call.arg(2), window.scope_addr(), pending, first);
        }
    }
}

mid_hook! {
    REGISTER(ctx) -> Native = 0x10b9ff7, Skip = 0x10b9ffd => {
        if !HOLDS.lock().unwrap().register_native(HostWindowId::from_addr(ctx.rbx), ordered_events()) {
            return Exit::Skip;
        }
        ctx.rdx = ctx.rbx;
        ctx.rcx = ctx.rax;
        Exit::Native
    }
}

mid_hook! {
    UNREGISTER(ctx) -> Kill = 0x10ba084, Native = 0x10ba08d, Skip = 0x10ba0bb => {
        // Branch before the original world load. Both destructor paths must
        // still tear down the GUI, without holding HOLDS across the virtual call.
        let ordered = ordered_events();
        let owns_world = !ordered || super::super::on_sim()
            || (panels::on_gui_thread() && world_executor().active_normal_lease_id().is_some());
        let mut holds = HOLDS.lock().unwrap();
        let before = holds.deferred_native_removals.len();
        if holds.remove_native(HostWindowId::from_addr(ctx.rdi), ordered, owns_world) {
            return if ctx.rcx == 0 { Exit::Native } else { Exit::Kill };
        }
        let queued = holds.deferred_native_removals.len() > before;
        drop(holds);
        if queued {
            world_executor().request_native_pause_flush();
        }
        if ctx.rcx != 0 {
            let m = hooked_memory();
            if let Err(error) = m.vslot(ctx.rcx, GuiWindow::KILL).and_then(|kill| m.call(kill, &[ctx.rcx])) {
                log!("drawing: event window teardown failed: {error}");
            }
        }
        Exit::Skip
    }
}

pub fn release_window_pause_hold(owner: HostWindowId) {
    HOLDS.lock().unwrap().close(owner);
}

pub fn reserve_window_pause_hold(owner: HostWindowId) {
    if !owner.is_null() && panels::uses_ordered_inputs() {
        HOLDS.lock().unwrap().reserve(owner);
    }
}

/// Big panels can acquire a native pause directly, outside event registration.
pub fn defer_native_pause_removal(owner: HostWindowId) {
    if owner.is_null() || !panels::uses_ordered_inputs() {
        return;
    }
    let mut holds = HOLDS.lock().unwrap();
    holds.close(owner);
    if holds.deferred_native_removals.len() >= MAX_WINDOWS * 2 {
        return;
    }
    holds.natively_registered.remove(&owner);
    let queued = holds.deferred_native_removals.insert(owner);
    drop(holds);
    if queued {
        world_executor().request_native_pause_flush();
    }
}

pub(in crate::drawing) fn clear_deferred_native_removals() {
    HOLDS.lock().unwrap().deferred_native_removals.clear();
}

pub(in crate::drawing) fn clear_world_event_state() {
    clear_deferred_native_removals();
    HOLDS.lock().unwrap().natively_registered.clear();
    RETIRED_QUESTIONS.lock().unwrap().ids.clear();
}

// The world owner performs the equivalent of 0x1aa090 for the whole batch.
// Compare pointer values only. The windows may already have been destroyed.
pub(in crate::drawing) fn flush_deferred_native_removals(m: &Memory, pause_state: usize) -> bool {
    use crate::drawing::sim_loop::WINDOWS_END;
    let mut holds = HOLDS.lock().unwrap();
    let removals = &mut holds.deferred_native_removals;
    if removals.is_empty() || pause_state == 0 {
        return false;
    }
    let Some(end_slot) = pause_state.checked_add(WINDOWS_END) else { return false };
    let (Ok(begin), Ok(end)) = (m.ptr(pause_state), m.ptr(end_slot)) else { return false };
    if begin == end {
        removals.clear();
        return false;
    }
    if begin == 0 || end < begin || !(end - begin).is_multiple_of(8) || (end - begin) / 8 > MAX_WINDOWS * 2 {
        return false;
    }
    let mut write_cursor = begin;
    for read in (begin..end).step_by(8) {
        let Ok(addr) = m.ptr(read) else { return false };
        if removals.contains(&HostWindowId::from_addr(addr)) {
            continue;
        }
        if write_cursor != read && m.write(write_cursor, &addr.to_le_bytes()).is_err() {
            return false;
        }
        write_cursor += 8;
    }
    if write_cursor != end && m.write(end_slot, &write_cursor.to_le_bytes()).is_err() {
        return false;
    }
    removals.clear();
    write_cursor != end
}

pub(super) fn reset() {
    WINDOWS.lock().unwrap().clear();
    // Native registrations survive a reset until the window destructor runs.
    let mut holds = HOLDS.lock().unwrap();
    for id in std::mem::take(&mut holds.windows).into_values().chain(holds.releases.drain(..)) {
        super::time::cancel(id);
    }
}

fn retire(call: &mut Call) {
    if let Some(answers) = WINDOWS.lock().unwrap().get_mut(&HostWindowId::from_addr(call.arg(0))) {
        answers.first_option = None;
        answers.buttons.clear();
    }
}

fn closed(call: &mut Call) {
    let host = HostWindowId::from_addr(call.arg(0));
    HOLDS.lock().unwrap().close(host);
    crate::drawing::gui_queue::events::retire_hosted(host);
}

fn destroy(call: &mut Call) {
    WINDOWS.lock().unwrap().remove(&HostWindowId::from_addr(call.arg(0)));
    closed(call);
}

// Simulation only marks identities. It never follows a GUI pointer.
fn removed(call: &mut Call) {
    if let Some(world) = World::from_addr(call.arg(0)) {
        let pending = QuestionId::new(call.arg(1) as i32);
        retire_event(world, pending);
        mark_question_retired(world_executor().world_incarnation(), pending);
    }
}

pub(in crate::drawing) fn mark_question_retired(incarnation: panels::WorldIncarnation, pending: QuestionId) {
    // Serialize with bind so no button can miss both retirement checks.
    let mut windows = WINDOWS.lock().unwrap();
    let mut tracker = RETIRED_QUESTIONS.lock().unwrap();
    let ids = tracker.for_world(incarnation);
    if !ids.contains(&pending) {
        if ids.len() == MAX_WINDOWS {
            ids.pop_front();
        }
        ids.push_back(pending);
    }
    for answers in windows.values_mut().filter(|a| a.pending == pending) {
        answers.retired = true;
    }
}

fn bind(m: &Memory, address: HostWindowId, button: DisplayedObjectId, option: u32) -> Result<()> {
    if button.is_null() || option >= MAX_OPTIONS {
        return Ok(());
    }
    let Some(root) = panels::ordered_root() else { return Ok(()) };
    let actor = root.viewer.seen_as();
    let Some(window) = EventWindow::from_addr(address.addr()) else { return Ok(()) };
    if !actor.normal() || !window.open(m)? {
        return Ok(());
    }
    let scope = window.scope_addr();
    if m.ptr(scope) != Ok(m.at(SCOPE_VTABLE)) {
        return Ok(());
    }
    let Ok(seed) = m.i32(scope + SEED) else { return Ok(()) };
    let Some(event) = window.event(m)? else { return Ok(()) };
    let pending_id = QuestionId::new(window.pending(m)?);
    let event_id = EventNumber(event.number(m)?);
    let Some(binding) = Binding::new(button, address, root) else { return Ok(()) };
    let mut windows = WINDOWS.lock().unwrap();
    if windows.len() >= MAX_WINDOWS && !windows.contains_key(&address) {
        return Ok(());
    }
    let is_retired = is_question_retired(root.incarnation, pending_id);
    let fresh = || Answers {
        window_lifetime: world_executor().next_binding_lifetime(),
        pending: pending_id,
        actor,
        retired: is_retired,
        first_option: None,
        buttons: BTreeMap::new(),
    };
    let answers = windows.entry(address).or_insert_with(fresh);
    if answers.pending != pending_id || answers.actor != actor {
        *answers = fresh();
    }
    answers.retired |= is_retired;
    if answers.buttons.len() < MAX_OPTIONS as usize {
        answers.first_option.get_or_insert(EventOptionIndex(option));
        let action = BoundAction::new(Target::EventOption {
            binding,
            window_lifetime: answers.window_lifetime,
            actor,
            pending_id,
            event_id,
            seed,
            option: EventOptionIndex(option),
        });
        answers.buttons.insert(button, Receiver::publish(button, action));
    }
    Ok(())
}

pub(super) fn lookup(address: HostWindowId, button: DisplayedObjectId) -> Option<BoundAction> {
    Some(WINDOWS.lock().unwrap().get(&address)?.buttons.get(&button)?.action.clone())
}

pub(super) fn posted(m: &Memory, address: HostWindowId, window_lifetime: BindingLifetime, pending: QuestionId) {
    if WINDOWS.lock().unwrap().get(&address).is_some_and(|a| a.window_lifetime == window_lifetime && a.pending == pending) {
        dismiss(m, address, pending);
    }
}

fn dismiss(m: &Memory, address: HostWindowId, pending: QuestionId) {
    let Some(window) = EventWindow::from_addr(address.addr()) else { return };
    if window.pending(m) == Ok(pending.get()) && window.open(m) == Ok(true) && CLOSE.call(m, [address.addr()]).is_ok() {
        HOLDS.lock().unwrap().close(address);
    }
}

pub(in crate::drawing) fn maintain_windows(m: &Memory) {
    HOLDS.lock().unwrap().flush();
    let retired: Vec<_> = WINDOWS.lock().unwrap().iter().filter_map(|(&address, a)| a.retired.then_some((address, a.pending))).collect();
    for (address, pending) in retired {
        dismiss(m, address, pending);
    }
}

#[cfg(test)]
mod tests;

mid_hook! {
    BIND(ctx) -> Append = APPEND => {
        ctx.rcx = ctx.r15 + BUTTONS;
        if super::super::on_main() {
            let m = hooked_memory();
            if let (Ok(button), Ok(option)) = (m.ptr(ctx.rbp + BUTTON), m.u32(ctx.rbp + OPTION_INDEX)) {
                let _ = bind(&m, HostWindowId::from_addr(ctx.r15), DisplayedObjectId::from_addr(button), option);
            }
        }
        Exit::Append
    }
}

replace_hook! {
    CLICK(ctx) => {
        if super::answer(HostWindowId::from_addr(ctx.rcx), DisplayedObjectId::from_addr(ctx.rdx)) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

// Native timeout runs under the original exclusive update. Flush the
// preceding ordered prefix before competing for the simulation's claim.
fn automatic(m: &Memory, address: HostWindowId, send: impl FnOnce() -> Result<usize>) -> Option<Result<()>> {
    if !ordered_events() {
        return None;
    }
    if !super::super::on_sim() && !(panels::on_gui_thread() && world_executor().active_normal_lease_id().is_some()) {
        return Some(Ok(()));
    }
    Some(automatic_ordered(m, address, send))
}

fn automatic_ordered(m: &Memory, address: HostWindowId, send: impl FnOnce() -> Result<usize>) -> Result<()> {
    let bound = WINDOWS.lock().unwrap().get(&address).map(|a| (a.actor, a.pending, a.window_lifetime, a.retired));
    let (actor, pending, lifetime) = if let Some((actor, pending, lifetime, retired)) = bound {
        if retired {
            return Ok(());
        }
        (actor, pending, Some(lifetime))
    } else {
        // Expiration runs before the open check in 0x10bbeb0. A closed
        // window can still have a manual answer waiting in the session.
        let window = EventWindow::from_addr(address.addr()).ok_or("missing event window")?;
        let pending = QuestionId::new(window.pending(m)?);
        let actor = if let Some(root) = panels::ordered_root() {
            root.viewer.seen_as()
        } else {
            let world = World::current(m)?.ok_or("missing event world")?;
            eu4_harmony_core_world::player::read(m, world).map_err(|e| e.message)?.seen_as()
        };
        (actor, pending, None)
    };
    if !actor.normal() || is_question_retired(world_executor().world_incarnation(), pending) {
        return Ok(());
    }
    let current = || {
        let windows = WINDOWS.lock().unwrap();
        match lifetime {
            Some(lifetime) => windows.get(&address).is_some_and(|a| a.window_lifetime == lifetime && a.pending == pending && !a.retired),
            None => !windows.contains_key(&address) && EventWindow::from_addr(address.addr()).is_some_and(|w| w.pending(m) == Ok(pending.get())),
        }
    };
    if !before_untracked_post(m) || !current() {
        return Ok(());
    }
    let world = World::current(m)?.ok_or("missing event world")?;
    let Some(claim) = EventClaim::reserve(world, pending) else { return Ok(()) };
    let result = claim.observe_choice(send).map_err(|e| e.message);
    if current() && EventWindow::from_addr(address.addr()).is_some_and(|w| w.open(m) == Ok(false)) {
        HOLDS.lock().unwrap().close(address);
    }
    result
}

replace_hook! {
    AUTO(ctx) => {
        let m = hooked_memory();
        let Some(result) = automatic(&m, HostWindowId::from_addr(ctx.rcx), || m.call(AUTO.original_addr(), &[ctx.rcx])) else { return Replace::Original };
        if let Err(error) = result { log!("drawing: automatic event answer failed: {error}"); }
        Replace::Return
    }
}
