//! Questions (GLOSSARY): the game's own events waiting for the player's
//! answer. Ordered sessions match the world's pending events to the
//! questions registered for display, including those awaiting a window.
//! [`count`] says how many wait, for advancing time too. The evidence is in
//! docs/game/diplomacy/questions-and-offers.md.
use super::commands::{before_untracked_post, EventClaim, EventOptionIndex, QuestionId};
use super::{map_manager, Ctx, GResult, Session};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::game_text;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{campaign::classes, Event, EventOption, EventWindow, InGameIdler, PendingEvent};
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::{
    questions::{args, Question, QuestionOption},
    Date,
};

use eu4_harmony_core_native::objects::campaign::{
    event_text,
    functions::{EVENT_DESCRIPTION_KEY, EVENT_OPTION_OPEN, SHOW_EVENT},
};

/// More than any game shows.
const MOST: usize = 10_000;
const MOST_OPTIONS: usize = 64;

/// The questions waiting for the player's answer, oldest first.
pub fn questions(Session { m, ctx, .. }: Session) -> GResult<Vec<Question>> {
    open(m, &ctx)?.iter().map(|w| read(m, w)).collect()
}

/// Answers a question with one of its options, as the player does in its
/// event window: the game has the answer once this returns, and applies it a
/// moment later. The question leaves the list before the next GUI pass.
pub fn answer(Session { m, ctx, .. }: Session, args::Answer { question, option }: args::Answer) -> GResult<()> {
    // Resolve the question only after earlier inputs have run.
    if !before_untracked_post(m) {
        return super::fail(super::Status::Rejected, "earlier ordered inputs are still pending");
    }
    let w = find(m, &ctx, question)?;
    let options = options(m, w.event)?;
    let Some(&chosen) = options.get(option as usize) else {
        return Err(checks::no_option(question, option));
    };
    if !may_choose(m, chosen, w.scope)? {
        return Err(checks::not_allowed(question, option));
    }
    let pending = QuestionId::new(w.id as i32);
    let Some(claim) = EventClaim::reserve(ctx.world, pending) else {
        return super::fail(super::Status::Rejected, format!("question {question} already has an answer in progress"));
    };
    let Some(window) = w.window else {
        claim.choose_pending(m, eu4_harmony_core_world::command_session(m, &ctx)?, w.record, EventOptionIndex(option))?;
        if let Some(h) = crate::hooks() {
            (h.retire_question)(pending);
        }
        return Ok(());
    };
    claim.choose(m, window, EventOptionIndex(option))?;
    if window.open(m)? {
        return Err(format!("the event window of question {question} stayed open").into());
    }
    Ok(())
}

/// How many questions wait in the campaign `ctx` was read from, also during
/// the daily update: it only reads memory, and calls neither the game nor
/// [`context`], which refuses then. Cheap: it reads no texts. Advancing time
/// stops on it (`super::time`), so on exactly the questions listed.
pub fn count(m: &Memory, ctx: &Ctx) -> GResult<usize> {
    Ok(open(m, ctx)?.len())
}

/// An open event window whose pending event still waits.
struct Window {
    window: Option<EventWindow>,
    record: PendingEvent,
    scope: usize,
    id: u32,
    event: Event,
    deadline: i32,
}

/// The world's pending events: id, event, deadline.
fn pending(m: &Memory, ctx: &Ctx) -> GResult<Vec<Window>> {
    let count = ctx.world.pending_event_count(m)?;
    if !(0..=MOST as i32).contains(&count) {
        return Err(format!("{count} pending events").into());
    }
    let data = ctx.world.pending_events(m)?;
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let Some(record) = PendingEvent::from_addr(data + i * PendingEvent::SIZE) else {
            return Err("null pending event record".to_string().into());
        };
        if let Some(event) = record.event(m)? {
            out.push(Window { record, id: record.id(m)? as u32, event, deadline: record.deadline(m)?, window: None, scope: 0 });
        }
    }
    Ok(out)
}

/// The open event windows among the map manager's popups whose pending event
/// still waits, oldest first. A window outlives its pending event when
/// something else answered it; choosing in it then would apply an option
/// again, so it is left out.
fn open(m: &Memory, ctx: &Ctx) -> GResult<Vec<Window>> {
    if let Some(h) = crate::hooks().filter(|h| (h.in_staged_game_session)()) {
        let mut pending = pending(m, ctx)?;
        let shown = (h.open_questions)();
        resolve_pending(m, &mut pending, &shown)?;
        return Ok(pending);
    }
    let Some(manager) = InGameIdler::from_addr(map_manager(m, ctx)?) else {
        return Err("unexpected map manager".to_string().into());
    };
    let mut pending = pending(m, ctx)?;
    for popup in manager.popups().read(m, MOST)? {
        let Some(window) = EventWindow::from_addr(popup.addr()) else {
            continue;
        };
        if !window.is_class(m, classes::EVENT_WINDOW)? || !window.open(m)? {
            continue;
        }
        let id = window.pending(m)? as u32;
        let Some(event) = window.event(m)? else {
            continue;
        };
        if let Some(w) = pending.iter_mut().find(|w| w.id == id && w.event == event) {
            w.window = Some(window);
            w.scope = window.scope_addr();
        }
    }
    let unhosted = crate::hooks().map_or_else(Vec::new, |h| (h.unhosted)());
    resolve_pending(m, &mut pending, &unhosted)?;
    Ok(pending)
}

fn resolve_pending(m: &Memory, pending: &mut Vec<Window>, shown: &[QuestionId]) -> GResult<()> {
    for w in pending.iter_mut() {
        if w.window.is_none() && shown.contains(&QuestionId::new(w.id as i32)) {
            w.scope = w.record.scope(m)?;
            if w.scope == 0 {
                return Err("missing question scope".to_string().into());
            }
        }
    }
    pending.retain(|w| w.scope != 0);
    Ok(())
}

fn find(m: &Memory, ctx: &Ctx, id: u32) -> GResult<Window> {
    match open(m, ctx)?.into_iter().find(|w| w.id == id) {
        Some(w) => Ok(w),
        None => Err(checks::not_found(id)),
    }
}

pub(super) fn options(m: &Memory, event: Event) -> GResult<Vec<EventOption>> {
    event
        .options()
        .slots(m, MOST_OPTIONS)?
        .into_iter()
        .enumerate()
        .map(|(i, slot)| slot.ok_or_else(|| format!("null event option in slot {i}").into()))
        .collect()
}

fn may_choose(m: &Memory, option: EventOption, scope: usize) -> GResult<bool> {
    Ok(EVENT_OPTION_OPEN.call(m, [option.addr(), scope])? as u8 != 0)
}

fn read(m: &Memory, w: &Window) -> GResult<Question> {
    let scope = w.scope;
    let mut open = Vec::new();
    for (index, option) in options(m, w.event)?.into_iter().enumerate() {
        if may_choose(m, option, scope)? {
            open.push(QuestionOption { option: index as u32, text: localize(m, scope, &option.name().read(m)?)? });
        }
    }
    Ok(Question {
        id: w.id,
        event: w.event.name().key(m)?,
        title: localize(m, scope, &w.event.title().read(m)?)?,
        description: description(m, w)?,
        deadline: Date(w.deadline),

        options: open,
    })
}

fn description(m: &Memory, w: &Window) -> GResult<String> {
    let scope = w.scope;
    let (_, key) = game_string::written(m, |slot| EVENT_DESCRIPTION_KEY.call(m, [w.event.addr(), slot, scope]))?;
    localize(m, scope, &key)
}

/// The text of the localisation key `key` in `scope`, as the event window
/// shows it, in plain text (`game_text::plain`).
pub(super) fn localize(m: &Memory, scope: usize, key: &[u8]) -> GResult<String> {
    Ok(game_text::plain(&event_text(m, scope, key)?))
}

/// How the game shows a question, the functions answering and reading
/// questions call, and how the event window calls them; the objects they
/// read are in `objects::campaign`.
pub fn points() -> Vec<Point> {
    vec![
        Point::method(classes::MAP_MANAGER, InGameIdler::SHOW_EVENT, SHOW_EVENT, "map manager shows one of the game's events"),
        // It makes the event window (0x10b9a50) and adds it to its own
        // popups (0x6ecae0, this in rcx).
        Point::keep(0x828c43usize, "4c 8b ce 4c 8b c5 48 8b d3 48 8b c8 e8 fc 0d 89 00 90 48 8b d0 48 8b cb e8 80 3e ec ff", "event window shown"),
    ]
}

crate::catalogue::bind! {
    eu4_harmony_remote::questions: QuestionRequest => QuestionAnswer;
    List => questions;
    Answer => answer;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::As;
    use crate::game::{
        buffers::{self, Image, Object},
        Caller, Fail, Status, Tag,
    };
    use eu4_harmony_core_native::objects::World;
    use std::cell::RefCell;

    /// An option the game does not let the player choose, and an event
    /// window that stays open when an option is chosen in it, in bytes
    /// neither uses, read by the game's functions below.
    const CLOSED: usize = 8;
    const STICKS: usize = 8;

    thread_local! {
        /// The options chosen, each with its window.
        static CHOSEN: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" fn choose(window: usize, option: usize) -> usize {
        let pending = unsafe { *((window + EventWindow::PENDING) as *const i32) };
        crate::game::commands::simulate_event_choice_push(QuestionId::new(pending));
        CHOSEN.with(|c| c.borrow_mut().push((window, option)));
        if unsafe { *((window + STICKS) as *const u8) } == 0 {
            unsafe { *((window + EventWindow::OPEN) as *mut u8) = 0 };
        }
        0
    }

    extern "C" fn option_open(option: usize) -> usize {
        (unsafe { *((option + CLOSED) as *const u8) } == 0).into()
    }

    /// France's questions: 3 (`flavor.1`, whose second option is closed)
    /// and 5 (its window stays open when chosen in), shown in event windows;
    /// and the window of 4, whose pending event no longer waits.
    struct France {
        image: Image,
        _objects: Vec<Object>,
        session: Session,
        windows: [usize; 3],
    }

    impl Drop for France {
        fn drop(&mut self) {
            for id in [3, 5] {
                crate::game::commands::retire_event(self.session.ctx.world, QuestionId::new(id));
            }
        }
    }

    fn france() -> France {
        let image = Image::new();
        let m = image.memory();
        image.function(EventWindow::CHOOSE.rva(), choose as *const ()).function(EVENT_OPTION_OPEN.rva(), option_open as *const ());
        let options = [Object::new(CLOSED + 8), Object::new(CLOSED + 8).u8(CLOSED, 1)];
        let event = Object::new(Event::OPTIONS + 0x10).vector(Event::OPTIONS, &options.iter().map(|o| o.at() as u64).collect::<Vec<_>>());
        let window = |pending: u32, sticks: bool| {
            Object::new(EventWindow::OPEN + 8)
                .u64(0, m.at(classes::EVENT_WINDOW) as u64)
                .u64(EventWindow::EVENT, event.at() as u64)
                .u32(EventWindow::PENDING, pending)
                .u8(EventWindow::OPEN, 1)
                .u8(STICKS, sticks.into())
        };
        let windows = [window(3, false), window(4, false), window(5, true)];
        let at = [windows[0].at(), windows[1].at(), windows[2].at()];
        let manager = Object::new(InGameIdler::POPUPS + 0x18)
            .u64(0, m.at(classes::MAP_MANAGER) as u64)
            .list(InGameIdler::POPUPS, windows.into_iter().map(|w| (w, false)).collect());
        let records = Object::new(2 * PendingEvent::SIZE);
        for (i, id) in [3u32, 5].into_iter().enumerate() {
            let at = i * PendingEvent::SIZE;
            records.set(at + PendingEvent::EVENT, &(event.at() as u64).to_le_bytes());
            records.set(at + PendingEvent::ID, &id.to_le_bytes());
            records.set(at + PendingEvent::SCOPE, &(event.at() as u64).to_le_bytes());
            records.set(at + PendingEvent::DEADLINE, &100i32.to_le_bytes());
        }
        let world = Object::new(World::PENDING_EVENT_COUNT + 4)
            .points_to(World::MAP_MANAGER, manager)
            .u64(World::PENDING_EVENTS, records.at() as u64)
            .i32(World::PENDING_EVENT_COUNT, 2);
        let fra = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        let country = Object::country(fra, 0);
        let countries = Object::countries(&[&country]);
        let session = buffers::session(m, world.at(), fra, country.at(), countries.at(), Caller::Remote(As::Player));
        let mut objects = vec![event, records, world, country, countries];
        objects.extend(options);
        France { image, _objects: objects, session, windows: at }
    }

    fn answering(france: &France, question: u32, option: u32) -> GResult<()> {
        answer(france.session, args::Answer { question, option })
    }

    #[test]
    fn the_displayed_question_ids_select_pending_scopes_in_native_order_after_a_tag_change() {
        let game = france();
        let m = game.image.memory();
        let ctx = &game.session.ctx;
        let native = open(m, ctx).unwrap();
        let mut staged = pending(m, ctx).unwrap();
        resolve_pending(m, &mut staged, &[QuestionId::new(5), QuestionId::new(4), QuestionId::new(3)]).unwrap();
        let ids = |questions: &[Window]| questions.iter().map(|w| w.id).collect::<Vec<_>>();
        assert_eq!(ids(&staged), ids(&native));
        assert_eq!(ids(&staged), [3, 5]);
        let mut next = pending(m, ctx).unwrap();
        resolve_pending(m, &mut next, &[QuestionId::new(5)]).unwrap();
        assert_eq!(ids(&next), [5]);
        assert!(next[0].window.is_none());
        assert_eq!(next[0].scope, next[0].record.scope(m).unwrap());
    }

    #[test]
    fn answering_waits_for_earlier_inputs_before_claiming_the_question() {
        use std::cell::Cell;
        thread_local! {
            static BLOCKED: Cell<bool> = const { Cell::new(false) };
            static EARLIER: Cell<Option<Ctx>> = const { Cell::new(None) };
        }
        crate::game::commands::set_before_untracked_post(|_| {
            if BLOCKED.get() {
                return false;
            }
            if let Some(ctx) = EARLIER.take() {
                EventClaim::reserve(ctx.world, QuestionId::new(3)).expect("earlier answer must claim first").posted();
            }
            true
        });
        let france = france();
        EARLIER.set(Some(france.session.ctx));
        BLOCKED.set(true);
        assert_eq!(answering(&france, 3, 0).unwrap_err().status, Status::Rejected);
        assert!(EARLIER.get().is_some());
        BLOCKED.set(false);
        assert_eq!(answering(&france, 3, 0).unwrap_err().status, Status::Rejected);
        assert!(EARLIER.get().is_none());
        assert!(CHOSEN.take().is_empty());
    }

    #[test]
    fn a_question_is_answered_by_choosing_the_option_in_its_window() {
        let france = france();
        let ctx = france.session.ctx;
        let reserve = || EventClaim::reserve(ctx.world, QuestionId::new(3));
        let ordered = reserve().unwrap();
        assert_eq!(answering(&france, 3, 0).unwrap_err().status, Status::Rejected);
        assert!(CHOSEN.take().is_empty());
        drop(ordered);
        france.image.function(EventWindow::CHOOSE.rva(), std::ptr::null());
        assert!(answering(&france, 3, 0).is_err());
        france.image.function(EventWindow::CHOOSE.rva(), choose as *const ());
        answering(&france, 3, 0).unwrap();
        assert!(reserve().is_none());
        assert_eq!(CHOSEN.with(|c| c.take()), [(france.windows[0], 0)]);
        // Its window is closed: the question is no longer listed.
        assert_eq!(count(france.session.m, &france.session.ctx).unwrap(), 1);
    }

    #[test]
    fn a_closed_window_without_a_queue_push_releases_the_question() {
        extern "C" fn rejected(window: usize, _: usize) -> usize {
            unsafe { *((window + EventWindow::OPEN) as *mut u8) = 0 };
            0
        }
        let france = france();
        france.image.function(EventWindow::CHOOSE.rva(), rejected as *const ());
        assert_eq!(answering(&france, 3, 0).unwrap_err().status, Status::Rejected);
        let ctx = france.session.ctx;
        assert!(EventClaim::reserve(ctx.world, QuestionId::new(3)).is_some());
    }

    #[test]
    fn a_question_or_an_option_the_window_does_not_offer_is_refused() {
        let france = france();
        let refused = |question, option| {
            let Err(Fail { status, message }) = answering(&france, question, option) else { panic!("question {question} was answered") };
            (status, message)
        };
        assert_eq!(refused(3, 1), (Status::Rejected, "the player may not choose option 1 of question 3".into()));
        assert_eq!(refused(3, 2), (Status::InvalidArgument, "question 3 has no option 2".into()));
        // Something else answered 4: its window is left alone.
        assert_eq!(refused(4, 0), (Status::NotFound, "no question 4".into()));
        assert_eq!(refused(9, 0), (Status::NotFound, "no question 9".into()));
        assert!(CHOSEN.with(|c| c.take()).is_empty());
        assert_eq!(refused(5, 0), (Status::Internal, "the event window of question 5 stayed open".into()));
        assert_eq!(refused(5, 0).0, Status::Rejected);
        assert_eq!(CHOSEN.take(), [(france.windows[2], 0)]);
    }
}

/// The refusals the framework words itself of a question and its options.
mod checks {
    use crate::game::{Fail, Status};

    /// The refusal of a number that names no question waiting.
    pub fn not_found(question: u32) -> Fail {
        Fail::new(Status::NotFound, format!("no question {question}"))
    }

    /// The refusal of an option a question does not have.
    pub fn no_option(question: u32, option: u32) -> Fail {
        Fail::new(Status::InvalidArgument, format!("question {question} has no option {option}"))
    }

    /// The refusal of an option of a question the player may not choose.
    pub fn not_allowed(question: u32, option: u32) -> Fail {
        Fail::new(Status::Rejected, format!("the player may not choose option {option} of question {question}"))
    }
}
