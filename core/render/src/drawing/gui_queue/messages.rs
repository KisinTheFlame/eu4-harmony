//! Keep the dispatcher's guards, pause command, map text, file output and
//! construction of the owned log entry on the simulation thread. The GUI
//! receives the same independent copies that the window and icon consume.
use super::native::{MESSAGE_SETTINGS_ICON, MESSAGE_SETTINGS_LOG, MESSAGE_SETTINGS_PAUSE, MESSAGE_SETTINGS_POPUP};
use super::pinned::{destroy_game_action, destroy_game_message, PinnedMessage};
use super::*;
use crate::drawing::{actions, panels::HostWindowId};
use eu4_harmony_core_native::objects::{
    campaign::{classes::MAP_MANAGER, globals::COUNTRY_MANAGER},
    gui::globals::OTHER_CAMERA,
    Province,
};
use eu4_harmony_core_world::{commands::before_untracked_post, Tag};
use std::{cell::RefCell, thread::LocalKey};

pub(in crate::drawing) fn window_has_action(id: HostWindowId) -> bool {
    stored::window_has_action(id)
}
const COPY: usize = 0x598d90;
const WINDOW: GameFunction<3> = GameFunction::at(0x8c1430);
const DECORATE: GameFunction<1> = GameFunction::at(0x10a0d60);
const ICON: GameFunction<4> = GameFunction::at(0x123f800);
const FILTER: GameFunction<3> = GameFunction::at(0x1240e50);
const DEFINITION: usize = 8;
const KIND: usize = 0x58;
const PLACE: usize = 0x48;
const SUPPRESS: usize = 0x8c;
const DECORATIONS: usize = 0x8d;
const LOG_ENTRY: usize = 0x50;
const LOG_FILTER: usize = 0x40;
const SELF: usize = 4;
const INTERESTING: usize = 8;
const OTHERS: usize = 12;
const ADD_LOG: usize = 0x228;
const ADD_ICON: usize = 0x2e8;
const ICON_SIZE: usize = 0x1d8;
const ICON_WINDOW: usize = 0x130;
const ICON_DONE: usize = 0x1d0;
const SHOW: usize = 0x68;
const FRONT: usize = 0x60;
const INTERFACE: usize = 0x1178;

#[derive(Default, Copy, Clone)]
struct Audience {
    viewer: bool,
    interesting: bool,
}
impl Audience {
    fn resolve(m: &Memory, msg: usize, viewer: Tag) -> Result<Self> {
        // The native predicate takes a pointer to the filter vector's data pointer.
        let matches = |flags: [i32; 4]| {
            let data = flags.as_ptr();
            FILTER.call(m, [msg, std::ptr::from_ref(&data) as usize, viewer.0 as usize]).map(|r| r as u8 != 0)
        };
        Ok(Self { viewer: matches([0, 1, 0, 0])?, interesting: matches([0, 0, 1, 0])? })
    }
    fn accepts(self, own: bool, interesting: bool, others: bool) -> bool {
        self.viewer && own || if self.interesting { interesting } else { others }
    }
    fn visible(self, m: &Memory, log: usize) -> Result<bool> {
        self.filter(m, log + LOG_FILTER)
    }
    fn filter(self, m: &Memory, at: usize) -> Result<bool> {
        let flags = m.ptr(at)?;
        Ok(self.accepts(m.i32(flags + SELF)? != 0, m.i32(flags + INTERESTING)? != 0, m.i32(flags + OTHERS)? != 0))
    }
}

pub(super) struct PreResolvedMessage {
    pub(super) viewer: Tag,
    date: i32,
    kind: i32,
    foreign_colony: bool,
    has_action: bool,
    audience: Audience,
    pub(super) names: edits::Names,
    pub(super) combat: Option<combat::Combat>,
}

enum Display {
    Window { hold: bool, decorations: bool },
    Icon(PinnedMessage),
}
struct Presentation {
    action: Option<stored::StoredActionHandle>,
    message: PinnedMessage,
    display: Display,
}

pub(super) struct DispatchedMessage {
    data: PreResolvedMessage,
    presentation: Option<Presentation>,
    log: OwnedEntry,
    sync_date: i32,
    batch_seq: u64,
}

// The idler takes a pointer to a unique owner, clearing it on transfer.
#[derive(Default)]
struct OwnedEntry(usize);
impl Drop for OwnedEntry {
    fn drop(&mut self) {
        if self.0 != 0 {
            let m = hooked_memory();
            if let Ok(delete) = m.vslot(self.0, 0) {
                let _ = m.call(delete, &[self.0, 1]);
            }
        }
    }
}

struct Capture {
    source: usize,
    ready: Option<Box<DispatchedMessage>>,
}
struct Active {
    idler: usize,
    data: PreResolvedMessage,
}
thread_local! {
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
    static ACTIVE_QUEUED_MESSAGE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

pub(super) struct Scope<T: 'static> {
    slot: &'static LocalKey<RefCell<Option<T>>>,
    previous: Option<T>,
}
impl<T> Scope<T> {
    pub(super) fn enter(slot: &'static LocalKey<RefCell<Option<T>>>, value: T) -> Self {
        Self { slot, previous: slot.replace(Some(value)) }
    }
}
impl<T> Drop for Scope<T> {
    fn drop(&mut self) {
        drop(self.slot.replace(self.previous.take()));
    }
}
pub(super) fn active<T>(f: impl FnOnce(&PreResolvedMessage) -> T) -> Option<T> {
    ACTIVE_QUEUED_MESSAGE.with_borrow(|s| s.as_ref().map(|a| f(&a.data)))
}
fn idler() -> Option<usize> {
    ACTIVE_QUEUED_MESSAGE.with_borrow(|s| s.as_ref().map(|a| a.idler))
}
fn capturing(msg: usize) -> bool {
    CAPTURE.with_borrow(|s| s.as_ref().is_some_and(|c| c.source == msg))
}

pub(super) fn dispatch(handler: usize, msg: usize, action: usize) {
    if crate::drawing::on_sim() {
        stored::drain();
    }
    let context = owner();
    let scope = Scope::enter(&CAPTURE, Capture { source: msg, ready: None });
    // Even an early return must consume the caller's message.
    unsafe { native::ORIGINAL_MESSAGE_DISPATCH.get()(handler, msg, action) };
    let ready = CAPTURE.take().and_then(|c| c.ready);
    drop(scope);
    if let Some(item) = ready {
        if let Err((context, mut item)) = super::try_stage_sim_dispatch(context, item) {
            let sync_date = item.sync_date();
            item.set_batch(super::next_sim_dispatch_batch_seq(), sync_date);
            let rejected = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(context, Item::Dispatch(item));
            drop(rejected);
        }
    }
}

pub(super) fn copy(m: &Memory, msg: usize, action: Option<usize>) -> PinnedMessage {
    type Constructor = unsafe extern "C" fn(usize, usize) -> usize;
    // The icon consumes just a message. A zeroed callable is empty.
    unsafe {
        let copy: Constructor = std::mem::transmute(m.at(COPY));
        let clone: Constructor = std::mem::transmute(m.at(native::MESSAGE_ACTION_CLONE));
        PinnedMessage::new_pinned(
            |dst, target| {
                copy(dst, msg);
                if let Some(source) = action {
                    clone(target, source);
                }
            },
            destroy_game_message,
            if action.is_some() { destroy_game_action } else { |_| {} },
        )
    }
}

fn capture(m: &Memory, world: usize, msg: usize, action: usize, settings: usize) -> Result<bool> {
    let pause = m.u8(settings + MESSAGE_SETTINGS_PAUSE)? != 0;
    let window = (pause || m.u8(settings + MESSAGE_SETTINGS_POPUP)? != 0) && m.u8(msg + SUPPRESS)? == 0;
    let icon = !window && m.u8(settings + MESSAGE_SETTINGS_ICON)? != 0;
    let log = m.u8(settings + MESSAGE_SETTINGS_LOG)? != 0;
    if !window && !icon && !log {
        return Ok(false);
    }
    let hold = window && pause && m.u8(m.at(OTHER_CAMERA))? != 0;
    let world = World::from_addr(world).ok_or("missing message world")?;
    let player = world.player(m)?;
    let mut viewer = player;
    if player.kind() == World::OBSERVE {
        let viewed = world.in_view(m)?;
        if viewed.valid() {
            viewer = viewed;
        }
    }
    let kind = m.i32(m.ptr(msg + DEFINITION)? + KIND)?;
    let foreign_colony = if kind == 3 {
        Province::from_addr(m.ptr(msg + PLACE)?).map(|p| p.owner(m)).transpose()?.is_some_and(|owner| owner.valid() && owner.index() != viewer.index())
    } else {
        false
    };
    let audience = if log { Audience::resolve(m, msg, viewer)? } else { Audience::default() };
    let window_kind = if window || icon { kind } else { 0 };
    let has_action = m.ptr(action + 0x38)? != 0;
    let data = PreResolvedMessage {
        has_action,
        viewer,
        date: world.date(m)?,
        kind,
        foreign_colony,
        audience,
        names: edits::resolve(m, msg, window_kind, viewer, foreign_colony)?,
        combat: combat::evaluate(m, msg, viewer, window_kind)?,
    };
    let presentation = if window || icon {
        let display = if icon { Display::Icon(copy(m, msg, None)) } else { Display::Window { hold, decorations: m.u8(msg + DECORATIONS)? != 0 } };
        Some(Presentation { message: copy(m, msg, None), action: if has_action { Some(stored::message(copy(m, msg, Some(action)))?) } else { None }, display })
    } else {
        None
    };
    let sync_date = data.date;
    let item = Box::new(DispatchedMessage { data, presentation, log: OwnedEntry::default(), sync_date, batch_seq: 0 });
    CAPTURE.with_borrow_mut(|s| s.as_mut().unwrap().ready = Some(item));
    Ok(window && pause && !hold)
}

mid_hook! {
    ROUTE(ctx) -> Native = 0x8c0848, Window = 0x8c0852, Pause = 0x8c08f2, Text = 0x8c0a93 => {
        let m = hooked_memory();
        if !capturing(ctx.r13) {
            return if m.u8(ctx.rax + MESSAGE_SETTINGS_POPUP).unwrap_or_default() != 0 { Exit::Window } else { Exit::Native };
        }
        match capture(&m, ctx.rbx, ctx.r13, ctx.rdi, ctx.r15) {
            Ok(true) => {
                // Enter after the native window registration branch. The
                // original dispatcher would pass a GUI window in RDI here.
                ctx.rbx = m.ptr(ctx.r12 + InGameIdler::PAUSE).unwrap_or_default();
                Exit::Pause
            }
            Ok(false) => Exit::Text,
            Err(e) => {
                log_once!("drawing: message unavailable: {e}");
                Exit::Text
            }
        }
    }
}
mid_hook! {
    PAUSE(ctx) -> Native = 0x8c092c, Skip = 0x8c0a8c => {
        let m = hooked_memory();
        if capturing(ctx.r13) && !before_untracked_post(&m) {
            return Exit::Skip;
        }
        ctx.rax = m.ptr(ctx.r12).unwrap_or_default();
        ctx.rcx = ctx.r12;
        Exit::Native
    }
}
// With a callable, the log's owning message is built by 0x8d4660, which
// reads the date and resolves a missing province from a country's capital.
// Transfer only after both log constructors have finished on the simulation thread.
mid_hook! {
    TAKE_ENTRY(ctx) -> Native = 0x8c0fae, File = 0x8c0fcc, Release = 0x8c0fb8 => {
        let m = hooked_memory();
        let entry = ctx.rsp() + LOG_ENTRY;
        if !capturing(ctx.r13) {
            ctx.rax = m.ptr(ctx.r12).unwrap_or_default();
            ctx.rdx = entry;
            return Exit::Native;
        }
        let Ok(ptr) = m.ptr(entry) else { return Exit::Release };
        if let Err(e) = stored::detach_log(&m, ptr) {
            log_once!("drawing: cannot own log action: {e}");
            return Exit::Release;
        }
        CAPTURE.with_borrow_mut(|s| {
            if let Some(item) = s.as_mut().and_then(|c| c.ready.as_mut()) {
                if m.write(entry, &0usize.to_le_bytes()).is_err() {
                    return Exit::Release;
                }
                item.log = OwnedEntry(ptr);
                Exit::File
            } else {
                Exit::Release
            }
        })
    }
}

impl DispatchedMessage {
    /// Post-`CSession::Update` world date at which vanilla `0x8148c5` expires
    /// and rebuilds `message_list` for this message's simulation batch.
    pub(super) fn sync_date(&self) -> i32 {
        self.sync_date
    }

    pub(super) fn batch_seq(&self) -> u64 {
        self.batch_seq
    }

    pub(super) fn set_batch(&mut self, seq: u64, sync_date: i32) {
        self.batch_seq = seq;
        self.sync_date = sync_date.max(self.data.date);
    }

    pub(super) fn show(mut self, m: &Memory, idler: usize) -> Result<()> {
        let _scope = Scope::enter(&ACTIVE_QUEUED_MESSAGE, Active { idler, data: self.data });
        let result = self.presentation.map_or(Ok(()), |p| p.show(m, idler));
        if self.log.0 != 0 {
            m.call(m.vslot(idler, ADD_LOG)?, &[idler, std::ptr::from_mut(&mut self.log.0) as usize])?;
        }
        result
    }
}

impl Presentation {
    fn show(mut self, m: &Memory, idler: usize) -> Result<()> {
        if matches!(self.display, Display::Icon(_)) && m.ptr(idler + INTERFACE)? == 0 {
            return Ok(());
        }
        let pinned::MessageParts { msg, action } = self.message.take_for_dispatch();
        let mut window = OwnedEntry(WINDOW.call(m, [0, msg, action])?);
        if window.0 == 0 {
            return Err("missing message window".into());
        }
        if let Some(handle) = self.action {
            stored::bind_window(window.0, handle);
        }
        active(|data| edits::remember(window.0, &data.names)).ok_or("missing message context")??;
        match self.display {
            Display::Window { hold, decorations } => {
                if decorations {
                    DECORATE.call(m, [window.0])?;
                }
                if hold {
                    actions::reserve_window_pause_hold(HostWindowId::from_addr(window.0));
                }
                QUEUE_POPUP.call(m, [idler, window.0])?;
                window.0 = 0;
            }
            Display::Icon(mut item) => {
                let addr = game_heap::new(m, ICON_SIZE)?;
                if addr == 0 {
                    return Err("out of game memory".into());
                }
                let msg = item.take_for_dispatch().msg;
                if let Err(e) = ICON.call(m, [addr, idler, window.0, msg]) {
                    game_heap::delete(m, addr, ICON_SIZE)?;
                    return Err(e);
                }
                window.0 = 0;
                let mut icon = OwnedEntry(addr);
                m.call(m.vslot(idler, ADD_ICON)?, &[idler, icon.0])?;
                icon.0 = 0;
            }
        }
        Ok(())
    }
}

mid_hook! {
    FACTORY(ctx) -> Native = 0x8c1464, Other = 0x8c146e, Local = 0x8c17ff, Foreign = 0x8c1767 => {
        if let Some(at) = idler() {
            ctx.r15 = at;
            return active(|p| {
                ctx.set_ecx(p.kind as u32);
                match (p.kind, p.foreign_colony) {
                    (3, true) => Exit::Foreign,
                    (3, false) => Exit::Local,
                    _ => Exit::Other,
                }
            }).unwrap();
        }
        let m = hooked_memory();
        ctx.rdx = m.ptr(m.at(WORLD)).unwrap_or_default();
        Exit::Native
    }
}
mid_hook! {
    DATE(ctx) -> Native = 0x123fee3, Queued = 0x123fee9 => {
        if let Some(date) = active(|p| p.date) {
            ctx.set_eax(date as u32);
            return Exit::Queued;
        }
        let m = hooked_memory();
        ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
        Exit::Native
    }
}
mid_hook! {
    AUDIENCE(ctx) -> Native = 0x1241b98, Filter = 0x1241bba, Show = 0x1241bca, History = 0x1241beb => {
        let m = hooked_memory();
        if let Some(audience) = active(|p| p.audience) {
            return if audience.visible(&m, ctx.rbx).unwrap_or(false) { Exit::Show } else { Exit::History };
        }
        if settings::ordered() {
            ctx.r8 = settings::viewer();
            return Exit::Filter;
        }
        ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
        Exit::Native
    }
}
mid_hook! {
    WIRE(ctx) -> Wire = 0x8c5a1d, Skip = 0x8c5b67 => {
        if active(|p| p.has_action).unwrap_or_else(|| hooked_memory().ptr(ctx.rsi + 0x300).unwrap_or(0) != 0) {
            Exit::Wire
        } else {
            Exit::Skip
        }
    }
}
replace_hook! {
    PARTICIPANTS(ctx) => {
        if !settings::ordered() {
            return Replace::Original;
        }
        let m = hooked_memory();
        let visible = settings::Participants::resolve(&m, ctx.rcx)
            .is_some_and(|p| Audience { viewer: p.own(), interesting: p.interesting }.filter(&m, ctx.rdx).unwrap_or(false));
        ctx.rax = usize::from(visible);
        Replace::Return
    }
}

fn open_icon(m: &Memory, icon: usize, idler: usize) -> Result<()> {
    let window = m.ptr(icon + ICON_WINDOW)?;
    if idler == 0 || window == 0 {
        return Ok(());
    }
    m.call(m.vslot(window, SHOW)?, &[window])?;
    let root = m.ptr(m.ptr(icon + ICON_WINDOW)? + GuiDialog::WINDOW)?;
    if root != 0 {
        m.call(m.vslot(root, FRONT)?, &[root])?;
    }
    QUEUE_POPUP.call(m, [idler, m.ptr(icon + ICON_WINDOW)?])?;
    m.write(icon + ICON_WINDOW, &0usize.to_le_bytes())?;
    m.write(icon + ICON_DONE, &[1])?;
    panels::scene_changed();
    Ok(())
}

fn dismiss_icon(m: &Memory, icon: usize) -> Result<()> {
    let window = m.ptr(icon + ICON_WINDOW)?;
    if window != 0 {
        stored::forget_window(HostWindowId::from_addr(window));
        m.call(m.vslot(window, GuiDialog::DECLINE)?, &[window])?;
    }
    m.write(icon + ICON_DONE, &[1])?;
    panels::scene_changed();
    Ok(())
}

replace_hook! {
    OPEN_ICON(ctx) => {
        if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
            return Replace::Original;
        }
        if let Err(e) = open_icon(&hooked_memory(), ctx.rcx, panels::gui_idler_addr()) {
            log_once!("drawing: message icon unavailable: {e}");
        }
        Replace::Return
    }
}

replace_hook! {
    DISMISS_ICON(ctx) => {
        if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
            return Replace::Original;
        }
        if let Err(e) = dismiss_icon(&hooked_memory(), ctx.rcx) {
            log_once!("drawing: message icon dismissal unavailable: {e}");
        }
        Replace::Return
    }
}

// Each site loads the world into a temporary register and then the idler
// into RCX. Retain both instructions on the native route.
macro_rules! layout {
    ($name:ident, $tmp:ident, $native:expr, $queued:expr) => {
        mid_hook! {
            $name(ctx) -> Native = $native, Queued = $queued => {
                if let Some(at) = idler() {
                    ctx.rcx = at;
                    return Exit::Queued;
                }
                let m = hooked_memory();
                ctx.$tmp = m.ptr(m.at(WORLD)).unwrap_or_default();
                Exit::Native
            }
        }
    };
}
layout!(BUTTON, rax, 0x8c508f, 0x8c5096);
layout!(LINE, rax, 0x8c5131, 0x8c5138);
layout!(PAIR, rax, 0x8c51c8, 0x8c51cf);
layout!(STYLE, rax, 0x8c5cf0, 0x8c5cf7);
layout!(NAVAL, rax, 0x8cbf5c, 0x8cbf63);
layout!(SUBJECT, rax, 0x8c3b30, 0x8c3b37);
layout!(SUBJECT_STYLE, rcx, 0x8c41b6, 0x8c41bd);
layout!(HEIR, rax, 0x8c68a7, 0x8c68ae);
layout!(HEIR_LINE, rax, 0x8c6946, 0x8c694d);
layout!(HEIR_PAIR, rax, 0x8c69dd, 0x8c69e4);
layout!(HEIR_STYLE, rax, 0x8c7603, 0x8c760a);
layout!(LAND, rcx, 0x8ca3ff, 0x8ca406);
layout!(FOOTER, rax, 0x10a0dce, 0x10a0dd5);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(WINDOW,"4c 89 44 24 18","Create a message popup"),
        Point::keep(ICON,"48 89 5c 24 10","Create a message list item"),
        Point::mid_hook(0x8c0842, "40 38 70 12 75 0a", "Queue a dispatched message after its guards", &ROUTE).uses(&[MESSAGE_SETTINGS_POPUP]),
        Point::keep(0x8c0848, "40 38 70 13 0f 84 a0 01 00 00", "Pause setting").uses(&[MESSAGE_SETTINGS_PAUSE]),
        Point::keep(0x8c0852, "41 80 bd 8c 00 00 00 00", "Window suppression").uses(&[SUPPRESS]),
        Point::keep(0x8c08be, "49 8b 14 24 49 8b cc ff 92 00 01 00 00", "Get the pause state").uses(&[0x100]),
        Point::method(MAP_MANAGER, 0x100, 0x8024d0, "Read the idler's pause state"),
        Point::keep(0x8024d0, "48 8b 81 18 04 00 00 c3", "The idler's pause state").uses(&[InGameIdler::PAUSE]),
        Point::keep(0x8c08f2, "49 8b cc e8 16 a1 e2 ff", "Check whether the message may pause the session"),
        Point::keep(0x8c08ce, "80 3d 7a f6 a7 01 00", "Window pause mode").uses(&[OTHER_CAMERA]),
        Point::mid_hook(0x8c0925, "49 8b 04 24 49 8b cc", "Order the message pause after earlier input", &PAUSE),
        Point::keep(0x8c092c, "ff 90 80 00 00 00", "Get the session for a pause").uses(&[0x80]),
        Point::keep(0x8c0991, "e8 ca 7e f8 ff 90 48 8b d0 48 8b cf e8 2e 99 c0 00", "Construct and post the pause command"),
        Point::keep(0x8c0a8c, "48 8b bd 60 04 00 00 41 80 7f 10 00 0f 84 db 02 00 00", "Continue with map text").uses(&[native::MESSAGE_SETTINGS_MAP]),
        Point::mid_hook(0x8c0fa5, "49 8b 04 24 48 8d 54 24 50", "Take ownership of a completed log entry", &TAKE_ENTRY).uses(&[LOG_ENTRY]),
        Point::keep(0x8c0fae, "49 8b cc ff 90 28 02 00 00", "Forward an owned log entry").uses(&[ADD_LOG]),
        Point::keep(0x8c0fb8, "48 8b 4c 24 50 48 85 c9 74 0a 48 8b 01 ba 01 00 00 00 ff 10", "Release an unused log entry").uses(&[LOG_ENTRY, 0]),
        Point::keep(0x8c0fcc, "48 83 7d b0 00", "Write the game log file"),
        Point::keep(COPY, "48 89 5c 24 18 48 89 6c 24 20", "Copy a message and its parameters"),
        Point::keep(DECORATE, "40 53 56 57 48 83 ec 40", "Set message decorations"),
        Point::keep(0x8c08a1, "41 80 bd 8d 00 00 00 00 74 08 48 8b c8 e8 ad 04 7e 00", "Decoration flag").uses(&[DECORATIONS]),
        Point::keep(0x8c1459, "48 8b 5a 08", "Message definition").uses(&[DEFINITION]),
        Point::mid_hook(0x8c145d, "48 8b 15 14 ea a7 01", "Select a message window from captured values", &FACTORY).uses(&[WORLD]),
        Point::keep(0x8c1464, "4c 8b ba 00 1e 00 00 8b 4b 58", "Message idler and kind").uses(&[World::MAP_MANAGER, KIND]),
        Point::keep(0x8c146e, "85 c9 0f 85 8a 00 00 00", "Select the message template"),
        Point::keep(0x8c1711, "49 8b 4e 48 48 85 c9 0f 84 e1 00 00 00", "Colony province").uses(&[PLACE]),
        Point::keep(0x8c171e, "48 8b 89 68 04 00 00", "Colony owner").uses(&[Province::OWNER]),
        Point::keep(0x8c1756, "48 c1 e9 20 48 c1 e8 20 66 3b c8 0f 84 98 00 00 00", "Compare colony owner and viewer"),
        Point::keep(0x8c1767, "b9 b0 05 00 00", "Foreign colony window"),
        Point::keep(0x8c17ff, "b9 b0 05 00 00", "Local colony window"),
        Point::keep(0x8c09fc, "b9 d8 01 00 00", "Message icon size").uses(&[ICON_SIZE]),
        Point::keep(0x8c0a53, "4c 8b c3 48 8b d0 e8 d2 09 00 00 90 4c 8b cf 4c 8b c0 49 8b d4 49 8b ce e8 90 ed 97 00", "Transfer the hidden window to its icon"),
        Point::keep(0x8c0a71, "49 8b 0c 24 4c 8b 81 e8 02 00 00 48 8b d0 49 8b cc 41 ff d0", "Add the message icon").uses(&[ADD_ICON]),
        Point::method(MAP_MANAGER, ADD_ICON, 0x824110, "Add a message to the right side"),
        Point::keep(0x824110, "48 89 5c 24 10 56 48 83 ec 20 48 83 b9 78 11 00 00 00", "Message icon owner").uses(&[INTERFACE]),
        Point::mid_hook_after_call(0x123fedc, "48 8b 05 95 ff 0f 01", "Supply the dispatch date to the icon", &DATE).uses(&[WORLD]),
        Point::keep(0x123fee3, "8b 80 d0 1d 00 00", "Message date").uses(&[World::DATE]),
        Point::keep(0x123fee9, "89 86 c8 01 00 00", "Set the icon date"),
        Point::replace_hook(0x123ffb0, "40 53 48 83 ec 20", "Open the message stored by an icon", &OPEN_ICON),
        Point::keep(0x123ffb9, "48 8b 89 30 01 00 00 48 85 c9 74 48 48 8b 01 ff 50 68 48 8b 93 30 01 00 00 48 8b 4a 08 48 85 c9 74 0d 48 8b 01 ff 50 60 48 8b 93 30 01 00 00 48 8b 0d 89 fe 0f 01 48 8b 89 00 1e 00 00 e8 e5 ca 4a ff 48 c7 83 30 01 00 00 00 00 00 00 c6 83 d0 01 00 00 01", "Display and release the icon's message window").uses(&[ICON_WINDOW, SHOW, GuiDialog::WINDOW, FRONT, WORLD, World::MAP_MANAGER, ICON_DONE]),
        Point::replace_hook(0x1240020, "40 53 48 83 ec 20 48 8b d9 48 8b 89 30 01 00 00", "Dismiss the message stored by an icon", &DISMISS_ICON)
            .uses(&[ICON_WINDOW]),
        Point::method(MAP_MANAGER, ADD_LOG, 0x80e670, "Send the message to the log"),
        Point::keep(0x80e670, "48 83 b9 78 11 00 00 00 74 10 48 8b 89 d0 12 00 00 48 85 c9 0f 85 66 34 a3 00", "Transfer to the current message log").uses(&[INTERFACE, 0x12d0]),
        Point::mid_hook(0x8c5a0f,"48 83 be 00 03 00 00 00","Bind the stored action to Go to",&WIRE).uses(&[0x300]),
        Point::keep(0x8c5a1d,"48 8b 4e 08 48 8b 01","Connect Go to"),
        Point::keep(0x8c5b67,"48 8b 9e 10 02 00 00","Continue with shields"),
        Point::replace_hook(FILTER, "48 89 74 24 08 48 89 7c 24 10 48 8b 05 6f ca 0f 01", "Classify message participants",&PARTICIPANTS).uses(&[COUNTRY_MANAGER]),
        Point::keep(0x1240f25, "48 8b 0e 83 79 04 00 74 10 66 44 3b c7 74 1e 49 c1 eb 20 66 45 3b c3 74 14 83 79 08 00 74 04 84 c0 75 0a 83 79 0c 00 74 11 84 c0 75 0d b0 01", "Log audience filters").uses(&[SELF, INTERESTING, OTHERS]),
        Point::mid_hook(0x1241b91, "48 8b 05 e0 e2 0f 01", "Apply log filters to the captured participants", &AUDIENCE).uses(&[WORLD]),
        Point::keep(0x1241b98, "80 b8 66 1e 00 00 07", "Log player kind").uses(&[World::PLAYER_KIND, World::OBSERVE as usize]),
        Point::keep(0x1241bba, "48 8d 53 40 48 8b ce e8 8a f2 ff ff 84 c0 74 21", "Log audience selection").uses(&[LOG_FILTER]),
        Point::keep(0x1241bca, "4c 8b 43 08 4d 8b c8 4d 8b 40 58 48 8d 54 24 20 48 8b 4b 70 e8 ad e8 ff ff", "Add the row to the visible log"),
        Point::keep(0x1241beb, "48 8b cb e8 dd 02 00 00", "Retain the message in log history"),
        Point::mid_hook_after_call(0x8c5088, "48 8b 05 e9 ad a7 01", "Message buttons", &BUTTON).uses(&[WORLD]),
        Point::keep(0x8c508f, "48 8b 88 00 1e 00 00", "Message buttons idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x8c512a, "48 8b 05 47 ad a7 01", "Message line spacing", &LINE).uses(&[WORLD]),
        Point::keep(0x8c5131, "48 8b 88 00 1e 00 00", "Message line spacing idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x8c51c1, "48 8b 05 b0 ac a7 01", "Paired message line spacing", &PAIR).uses(&[WORLD]),
        Point::keep(0x8c51c8, "48 8b 88 00 1e 00 00", "Paired message line spacing idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x8c5ce9, "48 8b 05 88 a1 a7 01", "Message style", &STYLE).uses(&[WORLD]),
        Point::keep(0x8c5cf0, "48 8b 88 00 1e 00 00", "Message style idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x8cbf55, "48 8b 05 1c 3f a7 01", "Naval combat style", &NAVAL).uses(&[WORLD]),
        Point::keep(0x8cbf5c, "48 8b 88 00 1e 00 00", "Naval combat style idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook_after_call(0x8c3b29, "48 8b 05 48 c3 a7 01", "Subject name button", &SUBJECT).uses(&[WORLD]),
        Point::keep(0x8c3b30, "48 8b 88 00 1e 00 00", "Subject name button idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook_after_call(0x8c41af, "48 8b 0d c2 bc a7 01", "Subject name style", &SUBJECT_STYLE).uses(&[WORLD]),
        Point::keep(0x8c41b6, "48 8b 89 00 1e 00 00", "Subject name style idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook_after_call(0x8c68a0, "48 8b 05 d1 95 a7 01", "Heir name button", &HEIR).uses(&[WORLD]),
        Point::keep(0x8c68a7, "48 8b 88 00 1e 00 00", "Heir name button idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x8c693f, "48 8b 05 32 95 a7 01", "Heir name line spacing", &HEIR_LINE).uses(&[WORLD]),
        Point::keep(0x8c6946, "48 8b 88 00 1e 00 00", "Heir name line spacing idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x8c69d6, "48 8b 05 9b 94 a7 01", "Paired heir name line spacing", &HEIR_PAIR).uses(&[WORLD]),
        Point::keep(0x8c69dd, "48 8b 88 00 1e 00 00", "Paired heir name line spacing idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x8c75fc, "48 8b 05 75 88 a7 01", "Heir name style", &HEIR_STYLE).uses(&[WORLD]),
        Point::keep(0x8c7603, "48 8b 88 00 1e 00 00", "Heir name style idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook_after_call(0x8ca3f8, "48 8b 0d 79 5a a7 01", "Land combat style", &LAND).uses(&[WORLD]),
        Point::keep(0x8ca3ff, "48 8b 89 00 1e 00 00", "Land combat style idler").uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x10a0dc7, "48 8b 05 aa f0 29 01", "Message footer decoration", &FOOTER).uses(&[WORLD]),
        Point::keep(0x10a0dce, "48 8b 88 00 1e 00 00", "Message footer decoration idler").uses(&[World::MAP_MANAGER]),
    ]
}

#[test]
fn log_filters_preserve_overlapping_participant_groups() {
    for viewer in [false, true] {
        for interesting in [false, true] {
            let audience = Audience { viewer, interesting };
            assert_eq!(audience.accepts(true, false, false), viewer);
            assert_eq!(audience.accepts(false, true, false), interesting);
            assert_eq!(audience.accepts(false, false, true), !interesting);
            assert!(audience.accepts(false, true, true));
            assert!(!audience.accepts(false, false, false));
        }
    }
}

#[test]
fn atomic_batch_stamps_post_update_sync_date_without_altering_icon_creation_date() {
    let mut pre_tick = DispatchedMessage {
        data: PreResolvedMessage {
            viewer: Tag(0),
            date: 100 * 24,
            kind: 0,
            foreign_colony: false,
            has_action: false,
            audience: Audience::default(),
            names: edits::Names::default(),
            combat: None,
        },
        presentation: None,
        log: OwnedEntry::default(),
        sync_date: 100 * 24,
        batch_seq: 0,
    };
    pre_tick.set_batch(7, 101 * 24);
    assert_eq!(pre_tick.batch_seq(), 7);
    assert_eq!(pre_tick.sync_date(), 101 * 24);
    assert_eq!(pre_tick.data.date, 100 * 24);
}
