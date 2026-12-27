//! The top bar owns these windows separately. GUI reload can rebuild the
//! buttons at the same addresses without changing the world or the date.
use super::super::{admitted_signal, Binding, BoundAction, DisplayedObjectId, HostWindowId, Receiver, ReceiverState, Target};
use super::{local_session, multiplayer, panels, ControlState, IdlerId, TimeControl};
use crate::drawing::{APP_SESSION, SESSION_ACTIVE_A, SESSION_ACTIVE_B};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooked_memory,
    hooks::Call,
    memory::Memory,
    objects::{campaign::classes, gui::window_gui, GuiElement, GuiWindow, InGameIdler},
    points::Point,
};

#[cfg(test)]
use eu4_harmony_core_native::{game_string, objects::gui::functions::TEXT_SET};
use panels::widgets::{Button, FrameTarget, WidgetPass};
use panels::{
    scripted::{CTRL_SCRIPT_CLEAR_HIDE_SLOT, CTRL_SCRIPT_HIDE_SLOT},
    topbar::{IDLER, SPEED},
    PublicationLease, PublicationRoot,
};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};

// The game initializes pause text with a word store and toggles it with
// the console command. Mirror both writes, never read W+0x74e1 in the GUI.
static PAUSE_TEXT: AtomicBool = AtomicBool::new(true);
const ENABLED_TEXT: usize = 0x1d2bcc8;

const DATE: usize = 0x690;
const PAUSE: usize = 0x698;
const AUTO: usize = 0x6a0;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x14374d0, "48 8b 01 48 8d 15 16 41 8b 00", "look up speed indicator button"),
        Point::keep(0x74c12c, "48 89 83 e8 74 00 00", "store initial province array table"),
        Point::keep(0xe5599f, "48 8d 15 3a 63 ed 00", "select pause text toggle message"),
        Point::keep(
            0x816dd9,
            "80 be f1 19 00 00 00 74 26 48 8b 86 30 03 00 00 48 8b 88 70 03 00 00 80 79 54 00 75 12 80 79 55 00 75 0c",
            "speed shortcut session checks",
        )
        .uses(&[InGameIdler::MULTIPLAYER, InGameIdler::APPLICATION, APP_SESSION, SESSION_ACTIVE_A, SESSION_ACTIVE_B]),
        Point::keep(0x810632, "83 7b 2c 25 75 12", "leave timeline playback before resuming").uses(&[InGameIdler::MODE, super::TIMELINE as usize]),
        Point::keep(0x143746b, "80 78 54 00 75 58 80 78 55 00 75 52 48 8b 0d fa 89 f0 00 e8 4d 78 33 ff 84 c0 75 42", "native speed receiver permission"),
        Point::mid_hook(0x14374c9, "48 8b 8e 80 06 00 00", "remember native speed receiver registration", &SPEED_RECEIVERS).uses(&[SPEED]),
        Point::keep(0x1432d55, "ff 90 80 00 00 00", "enable the speed indicator").uses(&[GuiElement::ENABLE]),
        Point::keep(0x74c11c, "66 c7 83 e0 74 00 00 01 01", "pause text starts enabled"),
        Point::mid_hook(0x74c125, "48 8d 05 0c e5 4e 01", "remember initial pause text visibility", &INITIAL_TEXT).uses(&[classes::PROVINCE_ARRAY]),
        Point::keep(0xe55992, "88 82 e1 74 00 00", "console changes pause text visibility"),
        Point::mid_hook(0xe55998, "48 8d 05 29 63 ed 00", "remember pause text visibility", &TOGGLE_TEXT).uses(&[ENABLED_TEXT]),
        Point::keep(0x1434111, "80 b8 e1 74 00 00 00 74 4b", "suppress both pause banners"),
        Point::observe(0x82b470, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "retire the old speed controls on GUI reload", 1, Some(rebuild), None),
        Point::observe(0x1436e40, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "invalidate top bar button bindings", 1, Some(rebuild), None),
        Point::keep(
            0x1432351,
            "49 8b 8f 80 06 00 00 48 8b 01 48 8d 15 76 95 8b 00 ff 50 68 48 8b 08 4c 8b 81 a8 00 00 00 8b d3 48 8b c8 41 ff d0",
            "speed indicator frame",
        )
        .uses(&[SPEED, GuiElement::FRAME]),
        Point::keep(0x1434123, "48 83 bb a0 06 00 00 00 48 8b 8b 98 06 00 00 0f b6 81 f5 00 00 00", "automatic and player pause banners").uses(&[
            AUTO,
            PAUSE,
            GuiWindow::OPEN,
        ]),
        Point::keep(0x1434152, "48 8b 41 30 48 83 c1 30 ff 90 88 00 00 00", "show the pause banner").uses(&[GuiWindow::GUI, window_gui::SHOW]),
        Point::keep(0x143417a, "48 8b 41 30 48 83 c1 30 ff 90 90 00 00 00", "hide the pause banner").uses(&[GuiWindow::GUI, window_gui::HIDE]),
        Point::keep(0x1432c99, "ff 90 00 03 00 00 48 8b 4d 77 48 8b 01 ff 90 88 00 00 00", "show the tablet play or pause button")
            .uses(&[CTRL_SCRIPT_CLEAR_HIDE_SLOT, GuiElement::SHOW]),
        Point::keep(0x1432cd3, "ff 90 f8 02 00 00", "hide the opposite tablet button").uses(&[CTRL_SCRIPT_HIDE_SLOT]),
        Point::keep(0x816b5a, "48 8b 86 f0 12 00 00 80 b8 f5 00 00 00 00", "modal menu blocks time controls").uses(&[InGameIdler::MENU, GuiWindow::OPEN]),
        Point::replace_hook(0x1437690, "48 8b 89 48 06 00 00", "increase game speed", &FASTER).uses(&[IDLER]),
        Point::replace_hook(0x14376a0, "48 8b 89 48 06 00 00", "decrease game speed", &SLOWER).uses(&[IDLER]),
        Point::replace_hook(0x14376b0, "48 89 5c 24 10 57 48 83 ec 20", "toggle the player pause", &TOGGLE),
        Point::replace_hook(0x14321d0, "48 89 5c 24 20 48 89 54 24 10", "project time controls and score together", &FRAME),
        Point::keep(0x1432209, "89 5d 77 3b 99 90 06 00 00", "compare the displayed date").uses(&[DATE]),
        Point::keep(0x14322a0, "49 8b 8f 80 06 00 00 48 8b 01 48 8d 15 77 95 8b 00 ff 90 98 00 00 00", "find DateText in the speed window")
            .uses(&[SPEED, GuiWindow::FIND_TEXT]),
        Point::replace_hook(0x14340b0, "40 53 48 83 ec 20 48 83 b9 98 06 00 00 00", "keep the published pause banners", &BANNERS).uses(&[PAUSE]),
    ]
}

// 0x1436e40 reaches this branch only for session +54/+55 or a positive
// 0x76ecd0 result. Preserve that decision even if the GUI is rebound later.
mid_hook! {
    SPEED_RECEIVERS(ctx) -> Next = 0x14374d0 => {
        ctx.rcx = hooked_memory().ptr(ctx.rsi + SPEED).unwrap_or_default();
        SPEED_HOST.set(HostWindowId::from_addr(ctx.rsi));
        invalidate();
        Exit::Next
    }
}

mid_hook! {
    INITIAL_TEXT(ctx) -> Next = 0x74c12c => {
        PAUSE_TEXT.store(true, Ordering::Relaxed);
        ctx.rax = hooked_memory().at(classes::PROVINCE_ARRAY);
        Exit::Next
    }
}

mid_hook! {
    TOGGLE_TEXT(ctx) -> Next = 0xe5599f => {
        PAUSE_TEXT.store(ctx.rax as u8 != 0, Ordering::Relaxed);
        ctx.rax = hooked_memory().at(ENABLED_TEXT);
        Exit::Next
    }
}

struct Controls {
    display: Option<(Display, bool, bool, bool, bool)>,
    date: Option<i32>,
    root: PublicationRoot,
    top: HostWindowId,
    speed: HostWindowId,
    widgets: Widgets,
    _receivers: Vec<Receiver>,
}

#[derive(Clone, Copy)]
struct Widgets {
    indicator: DisplayedObjectId,
    faster: DisplayedObjectId,
    play: DisplayedObjectId,
    pause: DisplayedObjectId,
    achievements: DisplayedObjectId,
    timeline: DisplayedObjectId,
}

thread_local! {
    static SPEED_HOST: Cell<HostWindowId> = const { Cell::new(HostWindowId::NONE) };
    static CONTROLS:RefCell<Option<Controls>>=const{RefCell::new(None)};
    static GENERATION:Cell<u64>=const{Cell::new(0)};
}

pub(in crate::drawing) fn invalidate() {
    GENERATION.set(GENERATION.get().wrapping_add(1));
    CONTROLS.take();
}

fn rebuild(_: &mut Call) {
    panels::topbar::invalidate();
    SPEED_HOST.set(HostWindowId::NONE);
    invalidate();
}

impl Controls {
    fn bind(m: &Memory, root: PublicationRoot, top: HostWindowId, speed: HostWindowId) -> Result<Self> {
        let generation = GENERATION.get();
        let valid = || GENERATION.get() == generation;
        let pass = WidgetPass::new(m, &valid);
        let mut receivers = Vec::new();
        let mut button = |name, control| {
            let owner = DisplayedObjectId::from_addr(pass.button(speed.addr(), name)?.map_or(0, |b| b.0));
            if !owner.is_null() {
                let binding = Binding::new(owner, top, root).ok_or("expired speed controls")?;
                receivers.push(Receiver::publish(binding.owner, BoundAction::new(Target::Time { binding, control })));
            }
            Ok::<_, String>(owner)
        };
        button(c"button_pause", TimeControl::Toggle)?;
        let indicator = button(c"speed_indicator", TimeControl::Toggle)?;
        let play = button(c"button_play", TimeControl::Toggle)?;
        let pause = button(c"button_pause_tablet", TimeControl::Toggle)?;
        let faster = if SPEED_HOST.get() == top {
            let faster = button(c"button_speedup", TimeControl::Faster)?;
            button(c"button_speeddown", TimeControl::Slower)?;
            faster
        } else {
            DisplayedObjectId::NONE
        };
        let achievements = DisplayedObjectId::from_addr(pass.button(speed.addr(), c"button_achievements")?.map_or(0, |b| b.0));
        let timeline = DisplayedObjectId::from_addr(pass.button(speed.addr(), c"button_timeline")?.map_or(0, |b| b.0));
        Ok(Self {
            date: None,
            display: None,
            root,
            top,
            speed,
            widgets: Widgets { indicator, faster, play, pause, achievements, timeline },
            _receivers: receivers,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Display {
    frame: usize,
    play: bool,
    normal: bool,
    automatic: bool,
}

impl Display {
    fn new(time: ControlState, has_auto: bool) -> Self {
        let paused = time.pause.is_paused();
        let automatic = paused && !time.pause.player_paused && has_auto;
        Self { frame: usize::from(time.speed.get()) + if paused { 6 } else { 1 }, play: paused, normal: paused && !automatic, automatic }
    }
}

fn banners(m: &Memory, top: HostWindowId, time: Option<ControlState>, valid: impl Fn() -> bool) -> Result<()> {
    let normal = DisplayedObjectId::from_addr(m.ptr(top.addr() + PAUSE)?);
    let auto = DisplayedObjectId::from_addr(m.ptr(top.addr() + AUTO)?);
    let display = time.filter(|_| !normal.is_null() && PAUSE_TEXT.load(Ordering::Relaxed)).map(|time| Display::new(time, !auto.is_null()));
    let widgets = WidgetPass::new(m, &valid);
    widgets.window(normal.addr(), display.is_some_and(|d| d.normal))?;
    widgets.window(auto.addr(), display.is_some_and(|d| d.automatic))?;
    if widgets.changed.get() {
        crate::drawing::staged::bump_gui_reuse_epoch();
    }
    Ok(())
}

fn banner_time(m: &Memory, idler: usize, p: &panels::Publication) -> Option<ControlState> {
    let viewer = p.root().viewer;
    (local_session(m, IdlerId::from_addr(idler)).is_some()
        && (viewer.is_observing() || viewer.acting_country().is_some())
        && p.player().session_sender == viewer.sender_tag())
    .then(|| super::expected_control_state(p.root(), p.time()))
}

pub(in crate::drawing) fn hide_banners(m: &Memory, idler: IdlerId) {
    let idler = idler.addr();
    if m.u8(idler + InGameIdler::MULTIPLAYER) != Ok(0) {
        return;
    }
    let Ok(top) = m.ptr(idler + panels::TOP).map(HostWindowId::from_addr) else { return };
    if !top.is_null() && m.ptr(top.addr() + IDLER) == Ok(idler) {
        let generation = GENERATION.get();
        let _ = banners(m, top, None, || generation == GENERATION.get());
    }
}

pub(in crate::drawing) fn project(m: &Memory, idler: IdlerId, lease: &PublicationLease<'_>) -> bool {
    if let Err(error) = update(m, idler.addr(), lease) {
        invalidate();
        log_once!("drawing: time controls unavailable: {error}");
        return false;
    }
    true
}

fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>) -> Result<()> {
    let root = lease.root();
    let top = HostWindowId::from_addr(m.ptr(idler + panels::TOP)?);
    if top.is_null() || m.ptr(top.addr() + IDLER)? != idler {
        invalidate();
        return Ok(());
    }
    let generation = GENERATION.get();
    let valid = || generation == GENERATION.get() && !lease.is_revoked();
    banners(m, top, banner_time(m, idler, lease.publication()), valid)?;
    if !valid() {
        return Ok(());
    }
    let speed = HostWindowId::from_addr(m.ptr(top.addr() + SPEED)?);
    if speed.is_null() {
        invalidate();
        return Ok(());
    }
    let current = CONTROLS.with_borrow(|slot| slot.as_ref().is_some_and(|c| c.top == top && c.speed == speed && c.root.same_context(&root)));
    if !current {
        invalidate();
        let generation = GENERATION.get();
        let controls = Controls::bind(m, root, top, speed)?;
        if lease.is_revoked() || GENERATION.get() != generation {
            return Ok(());
        }
        CONTROLS.replace(Some(controls));
    }
    let generation = GENERATION.get();
    let valid = || generation == GENERATION.get() && !lease.is_revoked();
    let pass = WidgetPass::new(m, &valid);
    let time = lease.publication().time();
    let date = time.date.raw();
    let bytes = time.date_text.as_bytes();
    let shown = CONTROLS.with_borrow(|slot| slot.as_ref().and_then(|c| c.date));
    if !bytes.is_empty() && (shown != Some(date) || m.i32(top.addr() + DATE)? != date) {
        if let Some(field) = pass.label(speed.addr(), c"DateText")? {
            pass.text(field, bytes)?;
            m.write(top.addr() + DATE, &date.to_le_bytes())?;
            CONTROLS.with_borrow_mut(|slot| {
                if let Some(controls) = slot {
                    controls.date = Some(date);
                }
            });
        }
    }
    if pass.changed.get() {
        crate::drawing::staged::bump_gui_reuse_epoch();
    }
    let state = super::expected_control_state(root, lease.publication().time());
    let display = Display::new(state, false);
    let widgets = CONTROLS.with_borrow(|slot| slot.as_ref().unwrap().widgets);
    // Native refreshes can overwrite the controls between passes. Reassert
    // them every time but only invalidate drawing for a new display.
    pass.frame(FrameTarget::Button(Button(widgets.indicator.addr())), display.frame as i32)?;
    pass.scripted(widgets.play.addr(), display.play)?;
    pass.scripted(widgets.pause.addr(), !display.play)?;
    let permissions = lease.publication().time().permissions;
    let faster = !permissions.faster_blocked;
    let timeline_enabled = display.play || m.i32(idler + InGameIdler::MODE).is_ok_and(|mode| mode == super::TIMELINE);
    for (owner, enabled) in [
        (widgets.indicator, !display.play || !permissions.resume_blocked),
        (widgets.faster, faster),
        (widgets.achievements, permissions.achievements_enabled),
        (widgets.timeline, timeline_enabled),
    ] {
        pass.enabled(Button(owner.addr()), enabled)?;
    }
    if pass.changed.get()
        && CONTROLS.with_borrow_mut(|slot| {
            slot.as_mut().is_some_and(|c| {
                let state = (display, permissions.resume_blocked, faster, permissions.achievements_enabled, timeline_enabled);
                c.display.replace(state) != Some(state)
            })
        })
    {
        crate::drawing::staged::bump_gui_reuse_epoch();
    }
    Ok(())
}

// The date and speed paths converge before the native country score walk.
// The GUI pass already owns all three, even on an unchanged date.
replace_hook! {
    FRAME(ctx) => {
        if ordered_idler(&hooked_memory(), ctx.rcx).is_some() { Replace::Return } else { Replace::Original }
    }
}

fn ordered_idler(m: &Memory, top: usize) -> Option<usize> {
    if !panels::uses_ordered_inputs() {
        return None;
    }
    m.ptr(top + IDLER).ok().filter(|&idler| !multiplayer(m, idler))
}

replace_hook! {
    BANNERS(ctx) => {
        let m = hooked_memory();
        let Some(idler) = ordered_idler(&m, ctx.rcx) else { return Replace::Original };
        let top = HostWindowId::from_addr(ctx.rcx);
        let generation = GENERATION.get();
        let time = panels::with_interface_session(|p| banner_time(&m, idler, p), || None).flatten();
        let _ = banners(&m, top, time, || generation == GENERATION.get());
        Replace::Return
    }
}

fn receive(m: &Memory, top: HostWindowId, control: TimeControl) -> bool {
    let Some(idler) = ordered_idler(m, top.addr()) else { return false };
    if idler == 0 || m.ptr(idler + panels::TOP) != Ok(top.addr()) {
        return true;
    }
    if !control.routes_input(m, IdlerId::from_addr(idler)) {
        return false;
    }
    let admitted = admitted_signal(|order, credential| credential.host == top && matches!(order.target, Target::Time { control: c, .. } if c == control));
    let press = match admitted {
        ReceiverState::Consumed => return true,
        // Only keyboard shortcuts may capture a fresh press.
        ReceiverState::Standalone => return true,
        ReceiverState::Admitted(press) => press,
    };
    if panels::ordered_root().is_some() && press.order.accepts_native(super::super::published(press.credential.object).as_ref()) {
        press.order.submit_receiver(m, press.credential.object, press.credential.press_stamp, idler);
    }
    true
}

replace_hook! {
    FASTER(ctx) => {
        if receive(&hooked_memory(), HostWindowId::from_addr(ctx.rcx), TimeControl::Faster) { Replace::Return } else { Replace::Original }
    }
}

replace_hook! {
    SLOWER(ctx) => {
        if receive(&hooked_memory(), HostWindowId::from_addr(ctx.rcx), TimeControl::Slower) { Replace::Return } else { Replace::Original }
    }
}

replace_hook! {
    TOGGLE(ctx) => {
        if receive(&hooked_memory(), HostWindowId::from_addr(ctx.rcx), TimeControl::Toggle) { Replace::Return } else { Replace::Original }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };
    use panels::PublishedTime;
    use panels::{GameSpeedStep, GuiPassGuard, PauseSnapshot, Revision};
    #[test]
    fn pending_and_settled_speed_change_the_display_before_the_next_publication() {
        use super::super::{enqueue, expected_control_state, settled};
        let _guard = panels::test_publication_lock();
        super::super::tests::publish(PublishedTime { speed: GameSpeedStep::new(2), ..Default::default() });
        let bus = panels::world_executor();
        let lease = bus.acquire().unwrap();
        let display = || Display::new(expected_control_state(lease.root(), lease.publication().time()), true);
        assert_eq!(display().frame, 3);
        let ticket = enqueue(TimeControl::Faster, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
        assert_eq!(display().frame, 4);
        settled(ticket, panels::TicketOutcome::Executed, Some(Revision::new(2)), Some(GameSpeedStep::new(1)));
        assert_eq!(display().frame, 2);
        enqueue(TimeControl::Toggle, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
        assert_eq!(display(), Display { frame: 7, play: true, normal: true, automatic: false });
    }

    #[test]
    fn same_day_speed_frames_and_pause_banners_follow_each_publication() {
        let mut time = PublishedTime::default();
        for speed in 0..=4 {
            time.speed = GameSpeedStep::new(speed);
            let frame = usize::from(speed) + 1;
            time.pause = PauseSnapshot::default();
            assert_eq!(Display::new((&time).into(), true), Display { frame, play: false, normal: false, automatic: false });
            time.pause.native_window_holds = 1;
            assert_eq!(Display::new((&time).into(), true), Display { frame: frame + 5, play: true, normal: false, automatic: true });
            assert_eq!(Display::new((&time).into(), false), Display { frame: frame + 5, play: true, normal: true, automatic: false });
            time.pause.player_paused = true;
            assert_eq!(Display::new((&time).into(), true), Display { frame: frame + 5, play: true, normal: true, automatic: false });
        }
    }

    #[test]
    fn multiplayer_keeps_the_native_frame_buttons_and_shortcuts_even_with_a_publication() {
        let _lock = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let top = Object::new(IDLER + 8);
        let idler = super::super::tests::local_idler().u64(panels::TOP, top.at() as u64);
        top.set(IDLER, &idler.at().to_ne_bytes());
        super::super::tests::publish(PublishedTime::default());
        assert_eq!(ordered_idler(m, top.at()), Some(idler.at()));
        idler.set(InGameIdler::MULTIPLAYER, &[1]);
        assert_eq!(ordered_idler(m, top.at()), None);
        for control in [TimeControl::Toggle, TimeControl::Faster, TimeControl::Slower] {
            assert!(!receive(m, HostWindowId::from_addr(top.at()), control));
            assert!(!control.shortcut(m, IdlerId::from_addr(idler.at())));
        }
        assert_eq!(panels::world_executor().pending_input_count(), 0);
    }

    #[test]
    fn standalone_signal_on_a_bound_speed_button_is_consumed_without_input() {
        let _lock = panels::test_publication_lock();
        let image = Image::new();
        let top = Object::new(IDLER + 8);
        let idler = super::super::tests::local_idler().u64(panels::TOP, top.at() as u64);
        top.set(IDLER, &idler.at().to_ne_bytes());
        super::super::tests::publish(PublishedTime::default());
        let host = HostWindowId::from_addr(top.at());
        let button = DisplayedObjectId::from_addr(42);
        let binding = Binding::new(button, host, panels::ordered_root().unwrap()).unwrap();
        let control = TimeControl::Faster;
        let _receiver = Receiver::publish(button, BoundAction::new(Target::Time { binding, control }));
        assert!(receive(image.memory(), host, control));
        assert_eq!(panels::world_executor().metrics().pending_ordered_inputs, 0);
    }

    #[test]
    fn every_pass_projects_the_same_day_and_reload_revokes_the_same_button_address() {
        use super::super::super::published;
        use std::ffi::{c_char, CStr};
        extern "C" fn find(root: usize, name: *const c_char, out: &mut usize) -> usize {
            let slot = match unsafe { CStr::from_ptr(name) }.to_bytes() {
                b"speed_indicator" => 1,
                b"button_play" => 2,
                b"button_pause_tablet" => 3,
                b"button_speedup" => 4,
                b"button_speeddown" => 5,
                b"button_pause" => 6,
                _ => return 0,
            };
            *out = unsafe { *((root as *const usize).add(slot)) };
            1
        }
        thread_local! {static DATE_PRESENT: Cell<bool> = const { Cell::new(true) };}
        extern "C" fn date_field(root: usize, name: *const c_char) -> usize {
            if !DATE_PRESENT.get() {
                return 0;
            }
            if unsafe { CStr::from_ptr(name) }.to_bytes() == b"DateText" {
                root + 64
            } else {
                0
            }
        }
        extern "C" fn set_date(field: usize, text: *const u8, _: usize) {
            if unsafe { game_string::text(text) } == b"11 Nov 1444" {
                unsafe { *((field - 8) as *mut usize) += 1 };
            }
        }
        extern "C" fn frame(button: usize, frame: usize) {
            unsafe { *((button + 8) as *mut usize) = frame }
        }
        extern "C" fn show(owner: usize) {
            frame(owner, 1)
        }
        extern "C" fn hide(owner: usize) {
            frame(owner, 0)
        }
        extern "C" fn enable(owner: usize, enabled: usize) {
            unsafe { *((owner + 16) as *mut usize) = enabled }
        }
        extern "C" fn clear(_: usize) {}
        extern "C" fn open(gui: usize) {
            unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 1 }
        }
        extern "C" fn close(gui: usize) {
            unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0 }
        }
        let _lock = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        image.function(0x1548920, find as *const ());
        use eu4_harmony_core_native::objects::gui::classes::{BUTTON, TEXT_BOX};
        image
            .u64(BUTTON + CTRL_SCRIPT_CLEAR_HIDE_SLOT, clear as *const () as u64)
            .u64(BUTTON + CTRL_SCRIPT_HIDE_SLOT, hide as *const () as u64)
            .u64(BUTTON + GuiElement::SHOW, show as *const () as u64)
            .u64(BUTTON + GuiElement::ENABLE, enable as *const () as u64)
            .u64(BUTTON + GuiElement::FRAME, frame as *const () as u64);
        let buttons = [(); 6].map(|_| Object::new(24).u64(0, m.at(BUTTON) as u64));
        image.function(TEXT_SET.rva(), set_date as *const ());
        let speed = Object::new(72)
            .u64(64, m.at(TEXT_BOX) as u64)
            .points_to(0, Object::new(0xa0).u64(GuiWindow::FIND_TEXT, date_field as *const () as u64).u64(0x78, m.at(0x1548920usize) as u64));
        for (index, button) in buttons.iter().enumerate() {
            speed.set((index + 1) * 8, &button.at().to_ne_bytes());
        }
        let window_methods = Object::new(0x98).u64(window_gui::SHOW, open as *const () as u64).u64(window_gui::HIDE, close as *const () as u64);
        let [normal, auto] = [(); 2].map(|_| Object::new(0x100).u64(GuiWindow::GUI, window_methods.at() as u64));
        let top = Object::new(AUTO + 8).u64(SPEED, speed.at() as u64).u64(PAUSE, normal.at() as u64).u64(AUTO, auto.at() as u64);
        let idler = super::super::tests::local_idler().u64(panels::TOP, top.at() as u64);
        top.set(IDLER, &idler.at().to_ne_bytes());
        super::super::tests::publish(PublishedTime::default());
        let pass = || drop(GuiPassGuard::enter(m, Some(idler.at())));
        pass();
        assert!(buttons[3..5].iter().all(|b| published(DisplayedObjectId::from_addr(b.at())).is_none()));
        SPEED_HOST.set(HostWindowId::from_addr(top.at()));
        invalidate();
        pass();
        let first = published(DisplayedObjectId::from_addr(buttons[0].at())).unwrap();
        assert!(buttons.iter().all(|b| published(DisplayedObjectId::from_addr(b.at())).is_some()));
        buttons[0].set(8, &0usize.to_ne_bytes());
        pass();
        assert_eq!(m.ptr(buttons[0].at() + 8), Ok(1));
        let mut time =
            PublishedTime { date: panels::SessionDate::new(123), date_text: panels::GameText::from_bytes(b"11 Nov 1444").unwrap(), ..Default::default() };
        for (rev, player, holds, frame, normal_open, auto_open) in [(2, false, 1, 10, 0, 1), (3, true, 1, 10, 1, 0), (4, false, 0, 5, 0, 0)] {
            time.permissions = panels::SpeedPermissions {
                unpause_allowed: true,
                can_change: true,
                resume_blocked: true,
                faster_blocked: rev != 4,
                achievements_enabled: false,
            };
            time.speed = GameSpeedStep::new(4);
            time.pause = PauseSnapshot { player_paused: player, ordered_window_holds: 0, native_window_holds: holds };
            super::super::world_executor()
                .publish_initial(Revision::new(rev), |b| {
                    let player = super::super::tests::PLAYER;
                    b.set_player(panels::PublishedPlayerState { session_sender: player, actor_country: Some(player), ..Default::default() })?;
                    b.set_time(time.clone())?;
                    Ok(())
                })
                .unwrap();
            pass();
            assert_eq!(m.ptr(speed.at() + 56), Ok(1));
            assert_eq!(m.i32(top.at() + DATE), Ok(123));
            assert_eq!(m.ptr(buttons[0].at() + 8), Ok(frame));
            assert_eq!(m.ptr(buttons[0].at() + 16), Ok(usize::from(frame <= 5)));
            assert_eq!(m.ptr(buttons[3].at() + 16), Ok(usize::from(rev == 4)));
            assert_eq!(m.ptr(buttons[1].at() + 8), Ok(usize::from(frame > 5)));
            assert_eq!(m.ptr(buttons[2].at() + 8), Ok(usize::from(frame <= 5)));
            assert_eq!(m.u8(normal.at() + GuiWindow::OPEN), Ok(normal_open));
            assert_eq!(m.u8(auto.at() + GuiWindow::OPEN), Ok(auto_open));
            PAUSE_TEXT.store(false, Ordering::Relaxed);
            pass();
            PAUSE_TEXT.store(true, Ordering::Relaxed);
            assert_eq!(m.u8(normal.at() + GuiWindow::OPEN), Ok(0));
            assert_eq!(m.u8(auto.at() + GuiWindow::OPEN), Ok(0));
        }
        assert_eq!(published(DisplayedObjectId::from_addr(buttons[0].at())).as_ref(), Some(&first));
        invalidate();
        pass();
        assert_eq!(m.ptr(speed.at() + 56), Ok(2));
        assert_ne!(published(DisplayedObjectId::from_addr(buttons[0].at())).as_ref(), Some(&first));
        // A rebuilt host can retain the native date before the label exists.
        invalidate();
        DATE_PRESENT.set(false);
        pass();
        assert_eq!(m.ptr(speed.at() + 56), Ok(2));
        DATE_PRESENT.set(true);
        pass();
        pass();
        assert_eq!(m.ptr(speed.at() + 56), Ok(3));
        assert_eq!(first.enqueue(), Err(panels::SubmitRefusal::Expired));

        // With both session flags clear, registration still admits both buttons.
        time.speed = GameSpeedStep::new(3);
        time.permissions = panels::SpeedPermissions::default();
        super::super::world_executor()
            .publish_initial(Revision::new(5), |b| {
                b.set_player(panels::PublishedPlayerState {
                    session_sender: super::super::tests::PLAYER,
                    actor_country: Some(super::super::tests::PLAYER),
                    ..Default::default()
                })?;
                b.set_time(time.clone())?;
                Ok(())
            })
            .unwrap();
        pass();
        assert_eq!(m.ptr(buttons[3].at() + 16), Ok(1));
        for button in &buttons[3..5] {
            let order = published(DisplayedObjectId::from_addr(button.at())).unwrap();
            let stamp = panels::world_executor().capture_press(order.lifetime());
            super::super::super::Action::from(order).apply(m, idler.at(), stamp).unwrap();
            pass();
            assert_eq!(m.ptr(buttons[3].at() + 16), Ok(1));
        }
        let expected = [panels::SpeedStepDirection::Faster, panels::SpeedStepDirection::Slower]
            .into_iter()
            .zip(&buttons[3..5])
            .map(|(dir, button)| {
                let binding = published(DisplayedObjectId::from_addr(button.at())).unwrap().lifetime();
                panels::InputPayload::Command { binding, command: panels::OrderedCommand::ChangeSpeed(dir) }
            })
            .collect::<Vec<_>>();
        super::super::tests::check_payloads(&expected, time.clone());
        pass();

        // A missing player and a missing publication both retire old banners.
        time.pause.player_paused = true;
        let bus = super::super::world_executor();
        bus.publish_initial(Revision::new(7), |b| {
            b.set_time(time)?;
            b.set_player(Default::default())?;
            Ok(())
        })
        .unwrap();
        normal.set(GuiWindow::OPEN, &[1]);
        pass();
        assert_eq!(m.u8(normal.at() + GuiWindow::OPEN), Ok(0));
        bus.reset_world(true);
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(super::super::tests::PLAYER)).unwrap();
        auto.set(GuiWindow::OPEN, &[1]);
        pass();
        assert_eq!(m.u8(auto.at() + GuiWindow::OPEN), Ok(0));
    }
}
