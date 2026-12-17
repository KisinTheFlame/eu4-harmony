//! An event window owns both its pending ID and a private scope. A second
//! window for the same event must not supply either one. Capture the option
//! index where the game adds its answer button. The index counts even
//! options the game left out of the list.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, hooked_memory,
    hooks::Call,
    memory::Memory,
    objects::{Event, EventWindow, PendingEvent, World},
    points::{GameFunction, Point},
};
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
        Point::keep(CLOSE, "c6 81 24 01 00 00 00 c3", "dismiss an event window").uses(&[EventWindow::OPEN]),
        Point::observe(0x7570b0, "40 55 41 56 48 83 ec 38 4c 63 81 ac 1e 00 00", "retire an answered event", 2, Some(removed), None),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Question {
    world: World,
    pending: i32,
}

impl Question {
    fn read(m: &Memory, world: World, window: EventWindow) -> Result<Option<Self>> {
        if !window.open(m)? || world.multiplayer(m)? != 0 {
            return Ok(None);
        }
        let Some(event) = window.event(m)? else { return Ok(None) };
        let pending = window.pending(m)?;
        let data = world.pending_events(m)?;
        if data == 0 {
            return Ok(None);
        }
        for i in 0..containers::bounded(world.pending_event_count(m)?, 10_000)? {
            let Some(record) = PendingEvent::from_addr(data + i * PendingEvent::SIZE) else { break };
            if record.id(m)? == pending && record.event(m)? == Some(event) {
                return Ok(Some(Self { world, pending }));
            }
        }
        Ok(None)
    }
}

struct Answers {
    question: Arc<Question>,
    answered: bool,
    buttons: BTreeMap<usize, u32>,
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
        claim(Question { world, pending: call.arg(1) as i32 });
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
        if let Some(question) = Question::read(m, world, window)? {
            let answered = windows.values().any(|w| *w.question == question && w.answered);
            windows.insert(address, Answers { question: Arc::new(question), answered, buttons: BTreeMap::new() });
        }
    }
    if let Some(answers) = windows.get_mut(&address).filter(|a| a.buttons.len() < MAX_OPTIONS as usize) {
        answers.buttons.insert(button, option);
    }
    Ok(())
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

pub(super) struct Answer {
    window: EventWindow,
    question: Weak<Question>,
    option: u32,
}

pub(super) fn lookup(address: usize, button: usize) -> Option<Answer> {
    let windows = WINDOWS.lock().unwrap();
    let answers = windows.get(&address)?;
    Some(Answer { window: EventWindow::from_addr(address)?, question: Arc::downgrade(&answers.question), option: *answers.buttons.get(&button)? })
}

impl Answer {
    pub(super) fn submit(self, m: &Memory) -> Result<()> {
        let question = self.question.upgrade().ok_or("event window retired")?;
        // A closed window can still receive a second click. More subtly,
        // an open one can outlive its pending event. The command itself
        // checks only that the event definition exists.
        if !self.window.open(m)? || self.window.pending(m)? != question.pending {
            return Ok(());
        }
        if !claim(*question) {
            CLOSE.call(m, [self.window.addr()])?;
            return Ok(());
        }
        // The window's scope and trigger decision belong to that event.
        // Do not rebuild the scope or evaluate the option trigger again.
        EventWindow::CHOOSE.call(m, [self.window.addr(), self.option as usize])?;
        #[cfg(feature = "dev")]
        log!("drawing: submitted event option {} for pending event {}", self.option, question.pending);
        Ok(())
    }
}
