//! Keep event content through GUI rebuilds. The game still creates, lays out,
//! names and binds the controls. Only the in-game idler can resolve sprites.
use super::{
    evaluate::{self, EvaluatedEvent, EvaluatedOption},
    game_string, hooked_memory, panels,
    pinned::PinnedEventScope,
    GameFunction, Memory, Point, Result, WORLD,
};
use crate::drawing::{
    actions::OPTION_INDEX,
    interaction,
    publication::{EventGoto, EventTarget, HoverContent, PublicationBuilder},
};
use eu4_harmony_core_native::objects::{
    camera::functions::LOOK_AT_POSITION,
    campaign::functions::{EVENT_DESCRIPTION_SITE, EVENT_LABEL_SITE, EVENT_OPTION_SITE, EVENT_TITLE_SITE},
    Event, EventOption, EventWindow,
};
use panels::{tooltips, DisplayedObjectId, HostWindowId, PublicationRoot};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

const MAX_WINDOWS: usize = 4096;
const MAX_ANSWERS: usize = 256;
pub(super) const GUI_WINDOW: usize = EventWindow::GUI_WINDOW;
const PICTURE: GameFunction<3> = GameFunction::at(0x10bbb60);

struct Controls {
    data: Arc<EvaluatedEvent>,
    root: PublicationRoot,
    gui: HostWindowId,
    serial: u64,
    scope: Option<Arc<Mutex<PinnedEventScope>>>,
    destinations: BTreeMap<DisplayedObjectId, Option<u32>>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
}

static WINDOWS: Mutex<BTreeMap<HostWindowId, Controls>> = Mutex::new(BTreeMap::new());

pub(super) fn building<T>(at: usize, data: Arc<EvaluatedEvent>, make: impl FnOnce() -> Result<T>) -> Result<T> {
    let root = panels::ordered_root().ok_or("missing event viewer")?;
    let window = HostWindowId::from_addr(at);
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let controls = Controls {
        data,
        root,
        serial: NEXT.fetch_add(1, Ordering::Relaxed),
        scope: None,
        gui: HostWindowId::NONE,
        destinations: BTreeMap::new(),
        tips: BTreeMap::new(),
    };
    {
        let mut windows = WINDOWS.lock().unwrap();
        if windows.len() >= MAX_WINDOWS || windows.contains_key(&window) {
            return Err("event window unavailable".into());
        }
        windows.insert(window, controls);
    }
    make().inspect_err(|_| retire(at))
}

fn remove_tips(gui: HostWindowId) {
    if !gui.is_null() && panels::on_gui_thread() {
        tooltips::retire_host(gui);
    }
}

pub(super) fn retire(at: usize) {
    let removed = WINDOWS.lock().unwrap().remove(&HostWindowId::from_addr(at));
    if let Some(controls) = removed {
        remove_tips(controls.gui);
    }
}

pub(super) fn clear() {
    let removed = std::mem::take(&mut *WINDOWS.lock().unwrap());
    for controls in removed.into_values() {
        remove_tips(controls.gui);
    }
}

fn edit<T>(at: usize, f: impl FnOnce(&mut Controls) -> T) -> Option<T> {
    WINDOWS.lock().unwrap().get_mut(&HostWindowId::from_addr(at)).map(f)
}

fn content(at: usize) -> Option<Arc<EvaluatedEvent>> {
    edit(at, |c| Arc::clone(&c.data))
}

fn begin(at: usize) -> Option<Arc<EvaluatedEvent>> {
    let (gui, data) = edit(at, |c| {
        c.destinations.clear();
        c.tips.clear();
        (std::mem::take(&mut c.gui), Arc::clone(&c.data))
    })?;
    remove_tips(gui);
    Some(data)
}

fn option(data: &EvaluatedEvent, rbp: usize) -> Option<&EvaluatedOption> {
    let index = hooked_memory().u32(rbp + OPTION_INDEX).ok()?;
    data.options.binary_search_by_key(&index, |o| o.option_index).ok().map(|i| &data.options[i])
}

fn bind_option(window: usize, button: usize, goto: usize, opt: &EvaluatedOption) {
    edit(window, |c| {
        if button != 0 && c.tips.len() < MAX_ANSWERS {
            if let Some(tip) = &opt.tooltip {
                c.tips.insert(DisplayedObjectId::from_addr(button), tip.clone());
            }
        }
        if goto != 0 && opt.has_goto && c.destinations.len() < MAX_ANSWERS + 1 {
            c.destinations.insert(DisplayedObjectId::from_addr(goto), Some(opt.option_index));
        }
    });
}

fn publish(m: &Memory, window: usize) -> bool {
    let gui = HostWindowId::from_addr(m.ptr(window + GUI_WINDOW).unwrap_or_default());
    let Some((root, elements)) = edit(window, |c| {
        c.gui = gui;
        (c.root, std::mem::take(&mut c.tips))
    }) else {
        return false;
    };
    if !tooltips::publish_window_host(gui, root, elements) {
        log_once!("drawing: event option text unavailable");
    }
    true
}

#[repr(C)]
struct SpriteSearch {
    window: usize,
    base: usize,
}

fn picture(m: &Memory, window: usize, data: &EvaluatedEvent, out: usize) -> Result<()> {
    // The native functor joins a prefix and a base. An empty prefix makes it
    // look up the complete candidate and assign the output only on success.
    let empty = game_string::empty();
    for name in &data.picture_candidates {
        let found = game_string::with_string(m, name, |base| {
            let search = SpriteSearch { window, base };
            PICTURE.call(m, [&raw const search as usize, empty.as_ptr() as usize, out])
        })?;
        if found as u8 != 0 {
            break;
        }
    }
    Ok(())
}

const TEXT: usize = 0x50;
const PICTURE_NAME: usize = 0x70;
const BASE: usize = 0x70;
const DESCRIPTION_KEY: usize = 0x10;
const EFFECT: usize = 0x30;
const COUNT: usize = 0x110;
const OPTION_PTR: usize = 0x10;

mid_hook! {
    TITLE(ctx) -> Native = 0x10ba2ca, Set = 0x10ba374 => {
        let Some(data) = begin(ctx.r15) else {
            ctx.rdx = hooked_memory().ptr(ctx.r15 + EventWindow::EVENT).unwrap_or_default() + Event::TITLE;
            return Exit::Native;
        };
        ctx.r12 = ctx.r15 + EventWindow::SCOPE;
        // SAFETY: the title string occupies the unused output slot until
        // the native title setter destroys it at 0x10ba3dd.
        unsafe { game_string::construct((ctx.rsp() + TEXT) as *mut u8, &data.title) };
        Exit::Set
    }
}

mid_hook! {
    SPRITE(ctx) -> Native = 0x10ba3f3, Set = 0x10bab81 => {
        let m = hooked_memory();
        let Some(data) = content(ctx.r15) else {
            let _ = m.write(ctx.rbp + COUNT, &(ctx.rax as u32).to_le_bytes());
            return Exit::Native;
        };
        let out = ctx.rsp() + PICTURE_NAME;
        // SAFETY: both locals are uninitialized. The native cleanup destroys
        // them and skips the candidate vector when its begin pointer is null.
        unsafe {
            game_string::construct(out as *mut u8, &[]);
            game_string::construct((ctx.rbp - BASE) as *mut u8, &[]);
        }
        ctx.r13 = 0;
        ctx.r14 = 2;
        if let Err(error) = picture(&m, ctx.r15, &data, out) {
            log_once!("drawing: event picture unavailable: {error}");
        }
        Exit::Set
    }
}

mid_hook! {
    DESCRIPTION(ctx) -> Native = 0x10bac6e, ResetSeed = 0x10bad52 => {
        let Some(data) = content(ctx.r15) else {
            ctx.r8 = ctx.r12;
            ctx.rdx = ctx.rbp - DESCRIPTION_KEY;
            return Exit::Native;
        };
        // SAFETY: the three locals destroyed at 0x10bb03b are now vacant.
        unsafe {
            game_string::construct((ctx.rbp - DESCRIPTION_KEY) as *mut u8, &[]);
            game_string::construct((ctx.rsp() + EFFECT) as *mut u8, &[]);
            game_string::construct((ctx.rsp() + TEXT) as *mut u8, &data.description);
        }
        Exit::ResetSeed
    }
}

mid_hook! {
    IMMEDIATE(ctx) -> Native = 0x10bad6d, Set = 0x10bb016 => {
        if content(ctx.r15).is_some() {
            return Exit::Set;
        }
        ctx.r9 = u32::MAX as usize;
        Exit::Native
    }
}

mid_hook! {
    WINDOW_GOTO(ctx) -> Native = 0x10bb3bf => {
        ctx.rbx = ctx.rax;
        ctx.rax = hooked_memory().ptr(ctx.r15 + EventWindow::EVENT).unwrap_or_default();
        edit(ctx.r15, |c| {
            if c.data.has_window_goto && ctx.rbx != 0 {
                c.destinations.insert(DisplayedObjectId::from_addr(ctx.rbx), None);
            }
        });
        Exit::Native
    }
}

mid_hook! {
    VISIBLE(ctx) -> Native = 0x10bb5c3, Test = 0x10bb5c8 => {
        let Some(data) = content(ctx.r15) else {
            ctx.rdx = ctx.r12;
            ctx.rcx = ctx.rdi;
            return Exit::Native;
        };
        // The native false branch restores the list box before advancing
        // the option index, including when the final option is hidden.
        ctx.rax = usize::from(option(&data, ctx.rbp).is_some());
        Exit::Test
    }
}

mid_hook! {
    LABEL(ctx) -> Native = 0x10bb6af, Set = 0x10bb6f4 => {
        let Some(data) = content(ctx.r15) else {
            ctx.rdx = ctx.rdi + EventOption::NAME;
            return Exit::Native;
        };
        let opt = option(&data, ctx.rbp);
        if let Some(opt) = opt {
            bind_option(ctx.r15, ctx.r12, ctx.rsi, opt);
        }
        // SAFETY: the native option loop destroys this local at 0x10bb8a8.
        let text = opt.map_or(&[][..], |o| o.label.as_slice());
        unsafe { game_string::construct((ctx.rsp() + TEXT) as *mut u8, text) };
        Exit::Set
    }
}

mid_hook! {
    OPTION_GOTO(ctx) -> Native = 0x10bb7e3, Test = 0x10bb7e8 => {
        let Some(data) = content(ctx.r15) else {
            ctx.rdx = ctx.r12;
            ctx.rcx = hooked_memory().ptr(ctx.rbp + OPTION_PTR).unwrap_or_default();
            return Exit::Native;
        };
        ctx.rax = usize::from(option(&data, ctx.rbp).is_some_and(|opt| opt.has_goto));
        Exit::Test
    }
}

// The epilogue restores all saved registers and then jumps through
// [rax + 0x2f0]. Supply a return target for that final jump so queued
// windows never enter the idler's open-event list.
const REGISTER: usize = 0x2f0;
extern "C" fn complete() {}
static RETURN: extern "C" fn() = complete;

mid_hook! {
    FINISH(ctx) -> Native = 0x10bbaef, Done = 0x10bbb04 => {
        let m = hooked_memory();
        if publish(&m, ctx.r15) {
            ctx.rax = &raw const RETURN as usize - REGISTER;
            return Exit::Done;
        }
        ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
        Exit::Native
    }
}

// The native constructor has finished copying the scope. Only the simulation
// thread reads it from now on. A capture may outlive retirement of the host.
pub(super) fn retain_scope(at: usize, scope: PinnedEventScope) {
    let scope = Arc::new(Mutex::new(scope));
    edit(at, |c| {
        if c.data.has_window_goto || c.data.options.iter().any(|o| o.has_goto) {
            c.scope = Some(scope.clone());
        }
    });
}

pub(in crate::drawing) fn capture_destinations(m: &Memory, world: &eu4_harmony_core_world::World, builder: &mut PublicationBuilder<'_>) {
    let root = builder.root();
    let windows: Vec<_> =
        WINDOWS.lock().unwrap().values().filter(|c| c.root.same_context(&root)).filter_map(|c| Some((c.serial, c.data.clone(), c.scope.clone()?))).collect();
    for (window, data, scope) in windows {
        let scope = scope.lock().unwrap();
        if let Err(error) = evaluate::destinations(m, world, &data, scope.scope_ptr(), |option, target| {
            builder.event_target(EventGoto { window, option }, target);
        }) {
            log_once!("drawing: event navigation unavailable: {error}");
        }
    }
}

fn destination(root: PublicationRoot, button: DisplayedObjectId) -> Option<EventTarget> {
    let (key, initial, data) = WINDOWS.lock().unwrap().values().filter(|c| c.root.same_context(&root)).find_map(|c| {
        let option = *c.destinations.get(&button)?;
        Some((EventGoto { window: c.serial, option }, c.root, c.data.clone()))
    })?;
    if initial == root {
        return match key.option {
            Some(i) => data.options.iter().find(|o| o.option_index == i)?.option_goto.clone(),
            None => data.window_goto.clone(),
        };
    }
    // An absent target in a later revision means the script no longer
    // resolves. Never navigate back to the construction-time province.
    panels::with_interface_session(|p| (p.root() == root).then(|| p.event_targets.get(&key).cloned()).flatten(), || None)?
}

pub(in crate::drawing) fn destination_tip(button: DisplayedObjectId) -> Option<HoverContent> {
    let target = destination(panels::ordered_root()?, button)?;
    (!target.tooltip.is_empty()).then(|| HoverContent::new(target.tooltip, panels::GameText::empty()))
}

fn go_to(button: DisplayedObjectId) -> Result<()> {
    let Some(root) = panels::ordered_root() else { return Ok(()) };
    let idler = panels::gui_idler_addr();
    if idler == 0 || button.is_null() {
        return Ok(());
    }
    if let Some(EventTarget { province, dest, .. }) = destination(root, button) {
        if interaction::selected_province() != Some(province) {
            interaction::select_map_province(root, province);
        }
        LOOK_AT_POSITION.call(&hooked_memory(), [idler, dest.x as usize, dest.y as usize])?;
    }
    Ok(())
}

replace_hook! {
    GOTO(ctx) => {
        if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
            return Replace::Original;
        }
        if let Err(error) = go_to(DisplayedObjectId::from_addr(ctx.rdx)) {
            log_once!("drawing: event destination unavailable: {error}");
        }
        Replace::Return
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(EVENT_TITLE_SITE, "49 8b 57 48 48 81 c2 e0 07 00 00", "supply the event title", &TITLE).uses(&[EventWindow::EVENT, Event::TITLE]),
        Point::keep(0x10ba304, "4d 8d 67 50", "scope kept across event layout").uses(&[EventWindow::SCOPE]),
        Point::keep(0x10ba374, "49 8b 4f 38 48 8b 01", "find the event title box").uses(&[GUI_WINDOW]),
        Point::keep(0x10ba38b, "48 8d 54 24 50", "event title output").uses(&[TEXT]),
        Point::mid_hook(0x10ba3ed, "89 85 10 01 00 00", "choose the first available event picture", &SPRITE).uses(&[COUNT]),
        Point::keep(0x10ba4b2, "41 be 02 00 00 00", "event picture cleanup state").uses(&[2]),
        Point::keep(0x10ba542, "4c 89 7d f0 48 8d 45 90 48 89 45 f8", "picture search captures the window and base name")
            .uses(const { &[BASE.wrapping_neg()] }),
        Point::keep(0x10bab69, "4c 8d 44 24 70 48 8d 4d f0 e8 e9 0f 00 00", "event picture output").uses(const { &[PICTURE_NAME, PICTURE.rva()] }),
        Point::keep(PICTURE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20", "look up an event picture by name"),
        Point::keep(0x10bab81, "48 83 7d 80 00 74 22", "apply a nonempty event picture"),
        Point::keep(0x10babaa, "4d 85 ed 74 2e", "skip the empty native picture vector"),
        Point::mid_hook(EVENT_DESCRIPTION_SITE, "4d 8b c4 48 8d 55 f0", "supply the event description", &DESCRIPTION)
            .uses(const { &[DESCRIPTION_KEY.wrapping_neg()] }),
        Point::mid_hook(0x10bad67, "41 b9 ff ff ff ff", "use the included immediate effects", &IMMEDIATE),
        Point::keep(0x10bb016, "49 8b 4f 38 48 8b 01", "find the event description box").uses(&[GUI_WINDOW]),
        Point::keep(
            0x10bb03b,
            "48 8d 4c 24 30 e8 1b a6 fd fe 90 48 8d 4c 24 50 e8 10 a6 fd fe 90 48 8d 4d f0 e8 06 a6 fd fe",
            "release event description strings",
        )
        .uses(const { &[EFFECT, TEXT, DESCRIPTION_KEY.wrapping_neg()] }),
        Point::mid_hook_after_call(0x10bb3b8, "48 8b d8 49 8b 47 48", "bind the event destination", &WINDOW_GOTO).uses(&[EventWindow::EVENT]),
        Point::mid_hook(EVENT_OPTION_SITE, "49 8b d4 48 8b cf", "use evaluated event option visibility", &VISIBLE),
        Point::keep(0x10bb5c8, "84 c0 0f 84 f4 02 00 00", "advance past a hidden option"),
        Point::keep(0x10bb63b, "4c 8b e0", "event option button in R12"),
        Point::keep(0x10bb65a, "48 8b f0", "event option destination button in RSI"),
        Point::mid_hook(EVENT_LABEL_SITE, "48 8d 97 88 00 00 00", "supply an event option label and bind its buttons", &LABEL).uses(&[EventOption::NAME]),
        Point::keep(0x10bb6f4, "49 8b 04 24 48 8b b8 90 02 00 00", "apply the event option label"),
        Point::mid_hook(0x10bb7dc, "49 8b d4 48 8b 4d 10", "use evaluated event option destination visibility", &OPTION_GOTO).uses(&[OPTION_PTR]),
        Point::keep(0x10bb7e8, "4c 8b 06 48 8b ce 84 c0", "check whether to display the destination button"),
        Point::keep(0x10bb8a3, "48 8d 4c 24 50 e8 b3 9d fd fe", "release the option label").uses(&[TEXT]),
        Point::keep(0x10bb8c4, "48 8b 7d e0 ff 85 20 01 00 00", "restore the list box and count a hidden option").uses(&[OPTION_INDEX]),
        Point::mid_hook_after_call(0x10bbae8, "48 8b 05 89 43 28 01", "publish the event controls without native registration", &FINISH).uses(&[WORLD]),
        Point::keep(
            0x10bbb04,
            "0f 28 b4 24 b0 01 00 00 48 81 c4 c8 01 00 00 41 5f 41 5e 41 5d 41 5c 5f 5e 5b 5d 48 ff a0 f0 02 00 00",
            "restore the event layout frame and tail call the registration method",
        )
        .uses(&[REGISTER]),
        Point::replace_hook(0x10c0210, "40 53 48 83 ec 40 48 8b 5a 10 48 85 db", "navigate to an evaluated event destination", &GOTO),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::{domain::dialogs::finder::Destination, Tag};
    use panels::{GameText, ProvinceId, SessionId, Viewer};

    #[test]
    fn navigation_follows_the_revision_without_retiring_the_question() {
        use crate::drawing::publication::Revision;
        let _lock = panels::test_publication_lock();
        let bus = panels::world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let first = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let make = |id, text: &[u8]| EventTarget {
            province: ProvinceId::new(id).unwrap(),
            dest: Destination { x: id as i16, y: 20 },
            tooltip: GameText::from_bytes(text).unwrap(),
        };
        let initial = make(12, b"A");
        let changed = make(18, b"B");
        let data = Arc::new(EvaluatedEvent {
            number: 7,
            has_window_goto: true,
            title: vec![],
            description: vec![],
            picture_candidates: Box::new([]),
            window_goto: Some(initial.clone()),
            first_visible_option: 3,
            options: Box::new([EvaluatedOption { option_index: 3, label: vec![], has_goto: true, option_goto: Some(initial.clone()), tooltip: None }]),
        });
        let at = 0x123;
        let window_hit = DisplayedObjectId::from_addr(7);
        let option = DisplayedObjectId::from_addr(8);
        building(at, data.clone(), || Ok(())).unwrap();
        let window = edit(at, |c| {
            c.destinations.insert(window_hit, None);
            c.serial
        })
        .unwrap();
        bind_option(at, 9, option.addr(), &data.options[0]);
        // No game code owns the test scope.
        retain_scope(at, unsafe { PinnedEventScope::new_pinned(|_| {}, |_| {}) });
        let scope = edit(at, |c| Arc::downgrade(c.scope.as_ref().unwrap())).unwrap();
        assert_eq!(destination(first, option), Some(initial.clone()));
        assert_eq!(destination(first, window_hit), Some(initial));
        let second = bus
            .publish_initial(first.revision.next(), |b| {
                b.event_target(EventGoto { window, option: Some(3) }, changed.clone());
                Ok(())
            })
            .unwrap();
        assert_eq!(destination(second, option), Some(changed.clone()));
        assert_eq!(destination_tip(option).unwrap().main, changed.tooltip);
        assert_eq!(destination(second, window_hit), None);
        assert!(content(at).is_some());
        retire(at);
        assert!(scope.upgrade().is_none());
        assert_eq!(destination(second, option), None);
    }

    #[test]
    fn rebuilding_an_event_retires_old_buttons_and_reuses_the_evaluation() {
        let _guard = panels::test_publication_lock();
        panels::world_executor().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let target = EventTarget { tooltip: GameText::from_bytes(b"Go").unwrap(), province: ProvinceId::new(12).unwrap(), dest: Destination { x: 10, y: 20 } };
        let tip = HoverContent::new(GameText::from_bytes(b"option").unwrap(), GameText::empty());
        let data = Arc::new(EvaluatedEvent {
            number: 7,
            has_window_goto: false,
            title: Vec::new(),
            description: Vec::new(),
            picture_candidates: Box::new([]),
            window_goto: None,
            options: Box::new([EvaluatedOption { option_index: 2, label: Vec::new(), has_goto: true, option_goto: Some(target), tooltip: Some(tip.clone()) }]),
            first_visible_option: 2,
        });
        let m = Memory { base: 0 };
        let mut window = [0usize; 8];
        let at = window.as_mut_ptr() as usize;
        let first = DisplayedObjectId::from_addr(2);
        let rebuild = |host: usize, button| {
            let retained = begin(at).unwrap();
            assert!(Arc::ptr_eq(&data, &retained));
            assert!(tooltips::lookup(first).is_none());
            assert_eq!(edit(at, |c| c.destinations.len()), Some(0));
            bind_option(at, button, button + 1, &retained.options[0]);
            m.write(at + GUI_WINDOW, &host.to_le_bytes()).unwrap();
            assert!(publish(&m, at));
            assert_eq!(tooltips::lookup(DisplayedObjectId::from_addr(button)), Some(tip.clone().into()));
            assert_eq!(edit(at, |c| c.destinations.len()), Some(1));
        };
        building(at, data.clone(), || {
            rebuild(1, first.addr());
            Ok(())
        })
        .unwrap();
        rebuild(4, 5);
        retire(at);
        assert!(content(at).is_none());
        assert!(tooltips::lookup(DisplayedObjectId::from_addr(5)).is_none());
        assert!(building(at, data, || Err::<(), _>("construction failed".into())).is_err());
        assert!(content(at).is_none());
    }
}
