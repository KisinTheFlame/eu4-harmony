//! An event window owns both its pending ID and a private scope. A second
//! window for the same event must not supply either one. Capture the option
//! index where the game adds its answer button. The index counts even
//! options the game left out of the list.
use super::{queue::Order, sending, Binding, Receiver, Source};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, hooked_memory,
    hooks::Call,
    memory::Memory,
    objects::{campaign::Tag, Event, EventWindow, PendingEvent, World},
    points::{GameFunction, Point},
};
use eu4_harmony_core_world::commands::{before_untracked_post, retire_event, EventClaim, QuestionId};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, Weak},
};

const BUTTONS: usize = 0x208;
const BUTTON: usize = 0x118;
const OPTION_INDEX: usize = 0x120;
const APPEND: usize = 0x10bb826;
const CLOSE: GameFunction<1> = GameFunction::at(0x10b9a20);
const MAX_WINDOWS: usize = 4096;
const MAX_OPTIONS: u32 = 256;

// Remote answers also need retirement with the drawing speed-up disabled.
pub(crate) fn event_retirement_point() -> Point {
    Point::observe(0x7570b0, "40 55 41 56 48 83 ec 38 4c 63 81 ac 1e 00 00", "retire an answered event", 2, Some(removed), None)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0x10ba1a0, "40 55 53 56 57 41 54 41 55 41 56 41 57", "build event options", 1, Some(retire), None),
        Point::observe(0x10ba030, "48 89 5c 24 10 48 89 6c 24 18", "destroy an event window", 2, Some(retire), None),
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
        Point::keep(CLOSE, "c6 81 24 01 00 00 00 c3", "dismiss an event window").uses(&[EventWindow::OPEN]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Question {
    world: World,
    pending: i32,
}

impl Question {
    fn record(self, m: &Memory, event: Event) -> Result<Option<PendingEvent>> {
        let Self { world, pending } = self;
        let data = world.pending_events(m)?;
        if data == 0 {
            return Ok(None);
        }
        for i in 0..containers::bounded(world.pending_event_count(m)?, 10_000)? {
            let Some(record) = PendingEvent::from_addr(data + i * PendingEvent::SIZE) else { break };
            if record.id(m)? == pending && record.event(m)? == Some(event) {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }
}

struct Answers {
    binding: Binding,
    player: Tag,
    event: Event,
    question: Arc<Question>,
    answered: bool,
    buttons: BTreeMap<usize, Receiver>,
}

// The simulation thread removes pending events. Share only identities,
// never follow a window pointer or invoke the game from that observer.
static WINDOWS: Mutex<BTreeMap<usize, Answers>> = Mutex::new(BTreeMap::new());

pub(super) fn reset() {
    WINDOWS.lock().unwrap().clear();
}

fn retire(call: &mut Call) {
    forget(call.arg(0));
}

fn forget(window: usize) {
    WINDOWS.lock().unwrap().remove(&window);
}

fn removed(call: &mut Call) {
    if let Some(world) = World::from_addr(call.arg(0)) {
        let pending = call.arg(1) as i32;
        claim(Question { world, pending });
        retire_event(world, QuestionId::new(pending));
    }
}

fn claim(question: Question) -> bool {
    let mut first = false;
    for window in WINDOWS.lock().unwrap().values_mut() {
        if *window.question == question && !window.answered {
            window.answered = true;
            first = true;
        }
    }
    first
}

fn bind(m: &Memory, address: usize, button: usize, option: u32) -> Result<()> {
    if button == 0 || option >= MAX_OPTIONS {
        return Ok(());
    }
    let mut windows = WINDOWS.lock().unwrap();
    if !windows.contains_key(&address) && windows.len() < MAX_WINDOWS {
        let (Some(world), Some(window)) = (World::current(m)?, EventWindow::from_addr(address)) else { return Ok(()) };
        let player = world.player(m)?;
        if !player.normal() || !window.open(m)? || world.multiplayer(m)? != 0 {
            return Ok(());
        }
        let Some(event) = window.event(m)? else { return Ok(()) };
        let question = Question { world, pending: window.pending(m)? };
        if question.record(m, event)?.is_some() {
            let answered = windows.values().any(|w| *w.question == question && w.answered);
            windows.insert(address, Answers { binding: Binding::new(), player, event, question: Arc::new(question), answered, buttons: BTreeMap::new() });
        }
    }
    if let Some(answers) = windows.get_mut(&address).filter(|a| a.buttons.len() < MAX_OPTIONS as usize) {
        let order = Order::Answer { binding: answers.binding, pending: answers.question.pending, option };
        // Drop before publishing even if a constructor repeats an option.
        answers.buttons.remove(&button);
        answers.buttons.insert(button, Receiver::publish(button, order));
    }
    Ok(())
}

fn offered(receiver: &Receiver) -> Option<u32> {
    let super::queue::Target::Native(Order::Answer { option, .. }) = receiver.action.target else { return None };
    receiver.current().then_some(option)
}

/// Resolve the original window only at the exclusive handoff. The game
/// filtered the choices at insertion. Its option trigger can change later
/// without changing the options it offered to this particular question.
pub(super) fn post(m: &Memory, binding: Binding, pending: i32, option: u32, changing: impl FnOnce()) -> Result<()> {
    let answer = {
        let windows = WINDOWS.lock().unwrap();
        let (&address, answers) = windows.iter().find(|(_, a)| a.binding == binding).ok_or("event window retired")?;
        if answers.question.pending != pending || !answers.buttons.values().any(|button| offered(button) == Some(option)) {
            return Err("event answer no longer offered".into());
        }
        answers.answer(address, option).ok_or("missing event window")?
    };
    sending(Source::Question(answer.window.addr()), || {
        if !answer.send(m, changing)? {
            return Err("event already retired".into());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;

mid_hook! {
    BIND(ctx) -> Append = APPEND => {
        ctx.rcx = ctx.r15 + BUTTONS;
        if super::super::on_main() {
            let m = hooked_memory();
            if let (Ok(button), Ok(option)) = (m.ptr(ctx.rbp + BUTTON), m.u32(ctx.rbp + OPTION_INDEX)) {
                let _ = bind(&m, ctx.r15, button, option);
            }
        }
        Exit::Append
    }
}

replace_hook! {
    CLICK(ctx) => {
        if super::answer(ctx.rcx, ctx.rdx) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

// 0x10bbeb0 can auto-select even after CHOOSE closed the window.
// Claim the same pending ID in either direction, leaving every unbound
// window and the game's timeout selection itself to the native sender.
fn send_choice(question: Question, actor: Tag, send: impl FnOnce() -> Result<usize>) -> Result<bool> {
    let Some(reservation) = EventClaim::reserve(question.world, actor, QuestionId::new(question.pending)) else { return Ok(false) };
    if !claim(question) {
        return Ok(false);
    }
    if let Err(error) = reservation.observe_choice(send) {
        for window in WINDOWS.lock().unwrap().values_mut().filter(|w| *w.question == question) {
            window.answered = false;
        }
        return Err(error.message);
    }
    Ok(true)
}

fn automatic(m: &Memory, address: usize, send: impl FnOnce() -> Result<usize>) -> Option<Result<bool>> {
    let (question, actor) = WINDOWS.lock().unwrap().get(&address).map(|a| (Arc::downgrade(&a.question), a.player))?;
    if !before_untracked_post(m) {
        return Some(Ok(false));
    }
    let Some(question) = question.upgrade() else { return Some(Ok(false)) };
    Some(send_choice(*question, actor, send))
}

replace_hook! {
    AUTO(ctx) => {
        if !super::super::on_main() {
            return Replace::Original;
        }
        let m = hooked_memory();
        let Some(result) = automatic(&m, ctx.rcx, || m.call(AUTO.original_addr(), &[ctx.rcx])) else {
            return Replace::Original;
        };
        if let Err(error) = result {
            log!("drawing: automatic event answer failed: {error}");
        }
        Replace::Return
    }
}

pub(super) struct Answer {
    window: EventWindow,
    player: Tag,
    event: Event,
    question: Weak<Question>,
    option: u32,
}

impl Answers {
    fn answer(&self, address: usize, option: u32) -> Option<Answer> {
        Some(Answer { window: EventWindow::from_addr(address)?, player: self.player, event: self.event, question: Arc::downgrade(&self.question), option })
    }
}

pub(super) fn lookup(address: usize, button: usize) -> Option<Answer> {
    let windows = WINDOWS.lock().unwrap();
    let answers = windows.get(&address)?;
    answers.answer(address, offered(answers.buttons.get(&button)?)?)
}

impl Answer {
    pub(super) fn submit(self, m: &Memory) -> Result<()> {
        self.send(m, || {}).map(|_| ())
    }

    fn send(self, m: &Memory, changing: impl FnOnce()) -> Result<bool> {
        if !before_untracked_post(m) {
            return Ok(false);
        }
        let question = self.question.upgrade().ok_or("event window retired")?;
        let world = World::current(m)?.ok_or("missing event world")?;
        if world != question.world || world.player(m)? != self.player || world.multiplayer(m)? != 0 || self.window.event(m)? != Some(self.event) {
            return Err("event or player changed".into());
        }
        // A closed window can still receive a second click. More subtly,
        // an open one can outlive its pending event. The command itself
        // checks only that the event definition exists.
        if !self.window.open(m)? || self.window.pending(m)? != question.pending {
            return Ok(false);
        }
        let Some(record) = question.record(m, self.event)? else {
            changing();
            CLOSE.call(m, [self.window.addr()])?;
            return Ok(false);
        };
        // Equality still belongs to the player. Leave an expired window
        // open and unclaimed so its ordinary update can answer it.
        if record.deadline(m)? < world.date(m)? {
            return Err("event answer expired".into());
        }
        // The window's scope and trigger decision belong to that event.
        // Do not rebuild the scope or evaluate the option trigger again.
        if !send_choice(*question, self.player, || {
            changing();
            EventWindow::CHOOSE.call(m, [self.window.addr(), self.option as usize])
        })? {
            // A queued answer can still be rejected, leaving this question open.
            return Ok(false);
        }
        #[cfg(feature = "dev")]
        log!("drawing: submitted event option {} for pending event {}", self.option, question.pending);
        Ok(true)
    }
}
