//! Ordered passes bind the live banners to simulation results. The GUI owns
//! widget lifetimes, dismissal and cycling. Other passes keep the game's
//! manager and capture its native tooltip strings when sealing the scene.
use super::TooltipContent;
use crate::input::GuiPos;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{gui::classes, GuiElement, GuiWindow, InGameIdler, World},
    points::{GameFunction, Point},
};

pub(super) const TUTORIAL: usize = 0x7483;
const OVERLAY_WINDOW: usize = 0x38;
const COUNT: usize = 0x72;
const STRIDE: usize = 0xa8;
const WINDOW: usize = 0x48;
const TOOLTIP: usize = 0x58;
const DYNAMIC: usize = 0x4b;
const SCOPE: usize = 0x38;
const FLAGS: usize = 0x40;
const POSITION: usize = 0x44;

const FIND: GameFunction<4> = GameFunction::at(0x154f650);
const BANNER: &[u8] = b"alerticon_banner";
struct ButtonList {
    elements: usize,
    names: usize,
}
const BUTTONS: [ButtonList; 3] =
    [ButtonList { elements: 0x5b8, names: 0x5d0 }, ButtonList { elements: 0x618, names: 0x630 }, ButtonList { elements: 0x5e8, names: 0x600 }];

pub(super) fn points() -> Vec<Point> {
    vec![
        SAVE.point(),
        Point::mid_hook(0xdf5dd9, "48 8b 05 98 a0 54 01", "resolve offer icon idler", &OFFER_ICON_IDLER).uses(&[WORLD]),
        Point::keep(0xdf5de0, "48 8b 88 00 1e 00 00", "native offer icon idler").uses(&[World::MAP_MANAGER]),
        Point::keep(0xdf5de7, "f3 0f 10 89 10 03 00 00", "read offer icon frame delta"),
        Point::keep(0x1dc3b8, "48 8b 59 08", "Names in the disabled alert array").uses(&[8]),
        Point::keep(0xe0cf5e, "41 80 7c 08 41 00", "Disabled alert flag").uses(&[0x41]),
        Point::keep(0xe021ed, "48 8d 8b 18 02 00 00 e8 87 a1 3d ff", "Disabled alert settings").uses(&[0x218]),
        Point::keep(0xe021fe, "8b 93 2c 02 00 00 48 8d 8b 18 02 00 00 ff c2 4c 8b c5 e8 0b e9 36 ff", "Disabled alert count").uses(&[0x22c]),
        Point::keep(0x170b20, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 54", "Resize the disabled alert names"),
        Point::keep(0x1dc380, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Look up a disabled alert"),
        Point::keep(0x1593c19, "ff 90 38 03 00 00", "Left button press callback"),
        Point::keep(0x1592e17, "ff 90 20 03 00 00", "Right button press callback"),
        Point::mid_hook(0xdf58ee, "4c 8b 0d 83 a5 54 01", "Resolve standard alerts from the GUI pass", &UPDATE_ROUTE),
        Point::keep(0xdf58f5, "41 80 b9 66 1e 00 00 07", "Native actor resolution"),
        Point::mid_hook(0xdf5bb2, "49 8b 9c 24 78 4c 00 00", "Native offer animation list", &OFFERS).uses(&[0x4c78]),
        Point::keep(0xdf5bba, "48 85 db 0f 84 a8 02 00 00", "Check pending offers"),
        Point::mid_hook(0xdf5e66, "44 8b 74 24 60", "Stop before native conditions after the last offer", &AFTER_OFFERS).uses(&[0x60]),
        Point::keep(0xdf5df6, "e8 f5 a7 28 00", "Preserve diplomatic offer timers"),
        Point::replace_hook(REBUILD_TOOLTIP, "89 54 24 10 48 89 4c 24 08", "Keep the projected tooltip during window creation", &TOOLTIP_BUILD),
        Point::replace_hook(0xe0ab40, "48 89 5c 24 10 48 89 74 24 18", "Keep the published fleet tooltip on hover", &DYNAMIC_BUILD),
        Point::replace_hook(0xe01070, "48 89 5c 24 18 48 89 54 24 10", "Dispatch the displayed alert", &LEFT),
        Point::replace_hook(0xe02120, "48 89 74 24 20 57 41 54 41 57 48 83 ec 20", "Validate dismissal of the displayed alert", &RIGHT),
        Point::keep(0xe0d650, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Drop a dismissed alert"),
        Point::mid_hook_after_call(0x1593c1f, "48 8d 8f c8 00 00 00", "Remember the displayed banner on left press", &PRESS_LEFT).uses(&[0xc8]),
        Point::keep(0x1593c26, "e8 75 f7 ff ff", "Continue button press"),
        Point::mid_hook_after_call(0x1592e1d, "c6 87 02 01 00 00 01", "Remember the displayed banner on right press", &PRESS_RIGHT).uses(&[0x102]),
        Point::keep(0x1592e24, "e9 88 01 00 00", "Continue right button press"),
        Point::keep(0x8153c9, "e8 92 04 5e 00", "Refresh alert banners"),
        Point::keep(0xb818c0, "48 8b 05 b1 e5 7b 01 44 38 b0 83 74 00 00", "tutorial overrides GUI tooltips").uses(&[TUTORIAL]),
        Point::keep(0xb81978, "49 8b 8f 78 16 00 00 48 85 c9 74 19 48 8b 41 38 80 b8 f5 00 00 00 00", "window with priority over alert tooltips").uses(&[
            InGameIdler::OVERLAY,
            OVERLAY_WINDOW,
            GuiWindow::OPEN,
        ]),
        Point::keep(0xb86b81, "49 8b 8f 00 14 00 00 e8 c3 92 27 00", "in-game alert tooltip manager").uses(&[InGameIdler::MESSAGE_ICON_HOLDER]),
        Point::keep(0xdffeb4, "49 8d 48 38 48 83 79 18 10", "alert tooltip scope").uses(&[SCOPE]),
        Point::keep(0xdffed5, "49 8d 7e 48", "first alert window").uses(&[WINDOW]),
        Point::keep(0xdffeeb, "48 8d 15 0e 68 f2 00 ff 50 68 49 3b c7", "match the alert's banner button").uses(&[GuiWindow::FIND_BUTTON]),
        Point::keep(0xdfff00, "48 81 c7 a8 00 00 00 83 fb 72 7c d4", "alert tooltip slot walk").uses(&[STRIDE, COUNT]),
        Point::keep(0xdfffa3, "83 fb 4b 75 0a 8b d3 49 8b ce e8 8e ab 00 00", "alert rebuilt on hover").uses(&[DYNAMIC]),
        Point::keep(0xdfffb5, "48 69 c8 a8 00 00 00 49 8d 56 58 48 03 d1 48 8b ce e8 c5 00 00 00", "copy a stored alert tooltip").uses(&[STRIDE, TOOLTIP]),
        Point::keep(0xe000ea, "48 8d 56 20", "delayed alert text").uses(&[game_string::OBJECT]),
        Point::keep(0xe00121, "0f b6 46 40 88 47 40 0f b6 46 41 88 47 41 0f b6 46 42 88 47 42 0f b6 46 43 88 47 43 48 8b 46 44", "alert flags and position")
            .uses(&[FLAGS, POSITION]),
        Point::keep(FIND, "40 55 48 83 ec 20 48 8d 6c 24 20 48 89 5d 10 48 63 da", "find an element in a window's name and pointer arrays"),
        Point::keep(0x154873d, "4c 8d 89 b8 05 00 00 4c 8d 81 d0 05 00 00 8b d5 48 8b cb e8 fb 6e 00 00", "first button list")
            .uses(&[BUTTONS[0].elements, BUTTONS[0].names]),
        Point::keep(0x1548761, "4c 8d 8f 18 06 00 00 4c 8d 87 30 06 00 00 8b d5 48 8b cb e8 d7 6e 00 00", "second button list")
            .uses(&[BUTTONS[1].elements, BUTTONS[1].names]),
        Point::keep(0x1548785, "4c 8d 8f e8 05 00 00 4c 8d 87 00 06 00 00 8b d5 48 8b cb e8 b3 6e 00 00", "third button list")
            .uses(&[BUTTONS[2].elements, BUTTONS[2].names]),
    ]
}

/// Equality key for a GUI button within this scene only. Never dereferenced.
#[derive(Debug, PartialEq, Eq)]
struct Banner(usize);

#[cfg(feature = "dev")]
pub(super) fn inspection_roots(m: &Memory, idler: usize) -> Result<Vec<usize>> {
    let manager = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
    if manager == 0 {
        return Ok(Vec::new());
    }
    (0..COUNT).filter(|&i| i != DYNAMIC).map(|i| m.ptr(manager + i * STRIDE + WINDOW)).collect()
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct AlertTooltips {
    enabled: bool,
    entries: Vec<(Banner, TooltipContent)>,
}

impl AlertTooltips {
    pub(super) fn capture(m: &Memory, idler: usize) -> Self {
        Self::read(m, idler).unwrap_or_else(|e| {
            log_once!("drawing: alert tooltips unavailable: {e}");
            Self::default()
        })
    }

    fn read(m: &Memory, idler: usize) -> Result<Self> {
        if !super::tooltip::enabled(m, idler)? {
            return Ok(Self::default());
        }
        if ordered() {
            return projected_tooltips(m, idler, None);
        }
        let Some(world) = World::current(m)? else { return Ok(Self::default()) };
        if world.map_manager(m)?.map(|v| v.addr()) != Some(idler) || world.clearing(m)? {
            return Ok(Self::default());
        }
        // The map switch governs every tooltip. These higher-priority
        // providers affect the game's banners only.
        let no_banners = Self { enabled: true, entries: Vec::new() };
        if m.u8(world.addr() + TUTORIAL)? != 0 {
            return Ok(no_banners);
        }
        let overlay = m.ptr(idler + InGameIdler::OVERLAY)?;
        if overlay != 0 && m.u8(m.ptr(overlay + OVERLAY_WINDOW)? + GuiWindow::OPEN)? != 0 {
            return Ok(no_banners);
        }
        let manager = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
        if manager == 0 {
            return Ok(no_banners);
        }
        Self::collect(m, manager, |window| banner(m, window))
    }

    fn collect(m: &Memory, manager: usize, mut find: impl FnMut(usize) -> Result<Option<Banner>>) -> Result<Self> {
        let mut entries = Vec::new();
        // Keep only owned strings within the budget, including spare capacity.
        let mut remaining = 1 << 20;
        for index in 0..COUNT {
            // 0xdfffa3 recomputes this slot. Diplomatic offers are a separate
            // live list beyond the fixed array and never enter this walk.
            if index == DYNAMIC {
                continue;
            }
            let slot = manager + index * STRIDE;
            let window = m.ptr(slot + WINDOW)?;
            if window == 0 || m.u8(window + GuiWindow::DEAD)? != 0 || m.u8(window + GuiWindow::OPEN)? == 0 {
                continue;
            }
            let tooltip = slot + TOOLTIP;
            let flags = m.u32(tooltip + FLAGS)?.to_le_bytes();
            if flags[2] != 0 {
                // An explicit position can belong to an earlier cursor.
                continue;
            }
            let Some(hit) = find(window)? else { continue };
            let main = text(m, tooltip)?;
            let delayed = text(m, tooltip + game_string::OBJECT)?;
            let size = main.capacity() + delayed.capacity();
            if size > remaining {
                continue;
            }
            remaining -= size;
            let position = GuiPos::new(m.i32(tooltip + POSITION)?, m.i32(tooltip + POSITION + 4)?);
            entries.push((hit, TooltipContent { main, delayed, flags, position }));
        }
        Ok(Self { enabled: true, entries })
    }

    /// Rotate the first title each publication so a missing font character
    /// or an upload failure cannot spend every scene's budget on one banner.
    pub(super) fn titles(&self, sequence: u64) -> impl Iterator<Item = &[u8]> {
        let (before, after) = self.entries.split_at(sequence as usize % self.entries.len().max(1));
        after.iter().chain(before).map(|(_, value)| value.main.as_slice())
    }

    /// Only the world owner checks replayed input. The simulation may
    /// advance while the GUI still shows the last complete publication.
    pub(super) fn unchanged(&self, m: &Memory, idler: usize) -> bool {
        !self.enabled || Self::read(m, idler).is_ok_and(|current| current == *self)
    }

    /// Whether the sealed scene permits displaying tooltips.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn get(&self, hit: usize) -> Option<&TooltipContent> {
        self.entries.iter().find(|(key, _)| key.0 == hit).map(|(_, value)| value)
    }
}

/// Do the read-only searches of 0x1548720 in the game's order. Its missing
/// button path reports an error and substitutes the GUI's fallback button.
fn banner(m: &Memory, window: usize) -> Result<Option<Banner>> {
    if m.ptr(window)? != m.at(classes::WINDOW) {
        return Ok(None);
    }
    for list in BUTTONS {
        let button = FIND.call(m, [BANNER.as_ptr() as usize, BANNER.len(), window + list.names, window + list.elements])?;
        if button == 0 {
            continue;
        }
        if m.ptr(button)? != m.at(classes::BUTTON) || m.u8(button + GuiElement::DEAD)? != 0 || m.u8(button + GuiElement::VISIBLE)? == 0 {
            return Ok(None);
        }
        return Ok((text(m, button + SCOPE)? == b"alert_scope").then_some(Banner(button)));
    }
    Ok(None)
}

/// 0xe00090 copies through the first NUL, ignoring any remaining bytes.
fn text(m: &Memory, at: usize) -> Result<Vec<u8>> {
    let mut bytes = game_string::read(m, at)?;
    if let Some(end) = bytes.iter().position(|&byte| byte == 0) {
        bytes.truncate(end);
    }
    Ok(bytes)
}

use super::{
    panels,
    publication::{world_executor, AlertAction, AlertSlotId, BindingLifetime, PressStamp, PublicationRoot, PublishedAlerts},
};
use eu4_harmony_core_native::{hooked_memory, objects::campaign::globals::WORLD};
use eu4_harmony_core_world::{
    self as game,
    domain::alerts::{self, Alert},
};
use std::{
    cell::{Cell, RefCell},
    sync::Mutex,
};

use alerts::{HIDE_WINDOW as HIDE, REBUILD_TOOLTIP, SET_BANNER, SET_ICON as ICON, SHOW_WINDOW as SHOW};
use game::domain::CheckedCall;
static SAVE: CheckedCall<1> = CheckedCall::direct(0xe0221f, "e8 6c 83 75 00", "Save changed alert settings");
const IDLER: usize = 0x20;
pub(super) use alerts::UPDATE as STEP;
mid_hook! {OFFER_ICON_IDLER(ctx)->Native=0xdf5de0,Ordered=0xdf5de7,Done=0xdf6e9b=>{
    let m=hooked_memory();
    if ordered(){
        ctx.rcx=m.ptr(ctx.r12+IDLER).unwrap_or_default();
        return if ctx.rcx==0{Exit::Done}else{Exit::Ordered}
    }
    ctx.rax=unsafe{*((m.base+WORLD) as *const usize)};
    Exit::Native
}}
const DISMISSED: usize = 0x40;
static PRIORITIES: Mutex<Option<[u8; COUNT]>> = Mutex::new(None);

use super::publication::GameText;
static DISABLED: Mutex<Vec<(AlertSlotId, GameText)>> = Mutex::new(Vec::new());

pub(super) fn disabled() -> Vec<(AlertSlotId, GameText)> {
    DISABLED.lock().unwrap().clone()
}

fn sync_disabled(m: &Memory, manager: usize) -> Result<()> {
    let mut list = Vec::new();
    for index in 0..COUNT {
        let at = manager + index * STRIDE;
        if m.u8(at + 0x41)? == 0 {
            continue;
        }
        let label = GameText::from_vec(game_string::read(m, at + TOOLTIP)?).map_err(|_| "disabled alert label too long")?;
        list.push((AlertSlotId::new(index).unwrap(), label));
    }
    *DISABLED.lock().unwrap() = list;
    Ok(())
}

pub(super) fn enable(m: &Memory, idler: usize, slot: AlertSlotId) -> Result<()> {
    let manager = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
    let settings = m.ptr(m.base + eu4_harmony_core_native::objects::application::globals::SETTINGS)?;
    if manager == 0 || settings == 0 {
        return Ok(());
    }
    let base = manager + slot.index() * STRIDE;
    if m.u8(base + 0x41)? == 0 {
        return Ok(());
    }
    let names = settings + 0x218;
    let count = m.u32(settings + 0x22c)? as usize;
    let index = GameFunction::at(0x1dc380).call(m, [names, base + STRIDE])? as u32 as usize;
    if index >= count || count > 4096 {
        return Ok(());
    }
    let data = m.ptr(names + 8)?;
    if index + 1 < count {
        let last = game_string::read(m, data + (count - 1) * game_string::OBJECT)?;
        // Move the last key over the removed key before the native array
        // destroys its tail. The settings array has no ordering semantics.
        unsafe {
            game_string::assign((data + index * game_string::OBJECT) as *mut u8, &last);
        }
    }
    GameFunction::at(0x170b20).call(m, [names, count - 1, base + STRIDE])?;
    m.write(base + 0x41, &[0])?;
    SAVE.target().call(m, [settings])?;
    sync_disabled(m, manager)
}

pub(super) fn seed(m: &Memory, idler: usize) {
    let read = || -> Result<[u8; COUNT]> {
        let manager = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
        if manager == 0 {
            return Err("missing alert manager".into());
        }
        sync_disabled(m, manager)?;
        let mut priorities = [0; COUNT];
        for (i, p) in priorities.iter_mut().enumerate() {
            *p = m.u8(manager + i * STRIDE + alerts::PRIORITY)?.min(3);
        }
        Ok(priorities)
    };
    *PRIORITIES.lock().unwrap() = read().ok();
}
pub(super) fn evaluate(m: &Memory, world: World, actor: bool) -> Option<PublishedAlerts> {
    if !actor {
        return Some(PublishedAlerts::default());
    }
    let priorities = (*PRIORITIES.lock().unwrap())?;
    alerts::evaluate(m, world, &priorities).map_err(|e| log_once!("drawing: alert publication unavailable: {e:?}")).ok()
}

#[derive(Default)]
struct Display {
    manager: usize,
    root: Option<PublicationRoot>,
    bindings: Vec<Binding>,
}
struct Binding {
    banner: Option<Banner>,
    lifetime: BindingLifetime,
    row: Alert,
    cursor: usize,
}
impl Binding {
    fn matches(&self, row: &Alert, hit: Option<&Banner>) -> bool {
        self.row.slot == row.slot && self.row.action == row.action && self.row.counts == row.counts && self.banner.as_ref() == hit
    }
}
thread_local! {
    static DISPLAY: RefCell<Display> = RefCell::new(Display::default());
    static HELD: Cell<Option<(PressStamp, bool)>> = const { Cell::new(None) };
    static CREATING: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn reset() {
    DISPLAY.take();
    HELD.take();
    *PRIORITIES.lock().unwrap() = None;
    DISABLED.lock().unwrap().clear();
}
fn ordered() -> bool {
    panels::on_gui_thread() && panels::uses_ordered_inputs()
}

fn decorate(m: &Memory, manager: usize, row: &Alert) -> Result<()> {
    let i = row.slot.index();
    let at = manager + i * STRIDE + TOOLTIP;
    // These strings belong to a constructed GUI slot. Keep the native copy
    // provider in sync for full passes, including the special fleet hover.
    unsafe {
        game_string::assign(at as *mut u8, row.instant.as_bytes());
        game_string::assign((at + game_string::OBJECT) as *mut u8, row.delayed.as_bytes());
    }
    if let Some(icon) = &row.decoration.overlay {
        game_string::with_output(m, |name| -> Result<()> {
            game_string::append_checked(m, name, icon.sprite.as_bytes())?;
            ICON.call(m, [manager, i, name, icon.hidden as usize, icon.frame as usize, icon.scale_bits as usize])?;
            Ok(())
        })?;
    }
    if let Some(alternate) = row.decoration.alternate_banner {
        SET_BANNER.call(m, [manager, i, 0, alternate as usize])?;
    }
    Ok(())
}

fn project(m: &Memory, manager: usize, root: PublicationRoot, rows: &PublishedAlerts) -> Result<()> {
    sync_disabled(m, manager)?;
    let old = DISPLAY.take();
    let same = old.manager == manager && old.root.is_some_and(|r| r.same_context(&root));
    let mut bindings = Vec::with_capacity(rows.active().len());
    let mut previous = old.bindings.into_iter().peekable();
    for index in 0..COUNT {
        let slot = AlertSlotId::new(index).unwrap();
        let prior = previous.next_if(|b| b.row.slot == slot).filter(|_| same);
        let at = manager + index * STRIDE;
        let Some(row) = rows.get(slot).filter(|r| r.priority < 3) else {
            if m.ptr(at + WINDOW)? != 0 || m.u8(at + DISMISSED)? != 0 {
                HIDE.call(m, [manager, index])?;
            }
            continue;
        };
        if prior.as_ref().is_none_or(|b| !b.matches(row, b.banner.as_ref())) {
            m.write(at + DISMISSED, &[0])?;
        }
        let created = if m.ptr(at + WINDOW)? == 0 {
            CREATING.set(manager);
            let result = SHOW.call(m, [manager, index]);
            CREATING.set(0);
            result? as u8 != 0
        } else {
            false
        };
        let window = m.ptr(at + WINDOW)?;
        let hit = if window != 0 {
            if created || prior.as_ref().is_none_or(|b| b.row != *row || b.banner.is_none()) {
                decorate(m, manager, row)?;
            }
            banner(m, window)?
        } else {
            None
        };
        if let Some(mut b) = prior.filter(|b| !created && b.matches(row, hit.as_ref())) {
            if b.row != *row {
                b.row = row.clone();
            }
            bindings.push(b);
        } else {
            bindings.push(Binding { banner: hit, lifetime: world_executor().next_binding_lifetime(), row: row.clone(), cursor: 0 });
        }
    }
    DISPLAY.set(Display { manager, root: Some(root), bindings });
    Ok(())
}

pub(in crate::drawing) fn owns_button(hit: usize) -> bool {
    DISPLAY.with_borrow(|d| hit != 0 && d.bindings.iter().any(|b| b.banner == Some(Banner(hit))))
}

/// Both the precise native hit and the GUI candidate use the active GUI
/// pass. A retired or hidden binding cannot fall back to its control name.
pub(super) fn projected_hover(m: &Memory, hit: usize) -> Result<panels::SnapshotHover> {
    use panels::SnapshotHover;
    if !owns_button(hit) && !panels::outliner::owns_button(hit) {
        return Ok(SnapshotHover::Unmanaged);
    }
    let idler = panels::gui_idler_addr();
    if idler == 0 {
        return Ok(SnapshotHover::Dismiss);
    }
    let tips = projected_tooltips(m, idler, Some(hit))?;
    Ok(tips.entries.into_iter().next().map_or(SnapshotHover::Dismiss, |(_, content)| SnapshotHover::Ready(content)))
}

fn projected_tooltips(m: &Memory, idler: usize, only: Option<usize>) -> Result<AlertTooltips> {
    let mut result = AlertTooltips { enabled: true, entries: Vec::new() };
    let overlay = m.ptr(idler + InGameIdler::OVERLAY)?;
    if overlay != 0 && m.u8(m.ptr(overlay + OVERLAY_WINDOW)? + GuiWindow::OPEN)? != 0 {
        return Ok(result);
    }
    let manager = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
    panels::with_interface_session(
        |p| {
            panels::outliner::tooltips(p, only, |button, tooltip| result.entries.push((Banner(button), tooltip)));
            let Some(rows) = p.alerts.as_ref().filter(|r| !r.tutorial) else { return Ok(()) };
            DISPLAY.with_borrow(|display| -> Result<()> {
                if display.manager != manager || display.root.is_none_or(|r| !r.same_context(&p.root())) {
                    return Ok(());
                }
                for b in &display.bindings {
                    if only.is_some_and(|hit| b.banner != Some(Banner(hit))) {
                        continue;
                    }
                    let Some(row) = rows.get(b.row.slot).filter(|r| r.flags[2] == 0 && *r == &b.row) else { continue };
                    let window = m.ptr(manager + row.slot.index() * STRIDE + WINDOW)?;
                    if window == 0 || m.u8(window + GuiWindow::DEAD)? != 0 || m.u8(window + GuiWindow::OPEN)? == 0 {
                        continue;
                    }
                    let Some(hit) = banner(m, window)?.filter(|h| Some(h) == b.banner.as_ref()) else {
                        continue;
                    };
                    result.entries.push((
                        hit,
                        TooltipContent {
                            main: row.instant.as_bytes().to_vec(),
                            delayed: row.delayed.as_bytes().to_vec(),
                            flags: row.flags,
                            position: GuiPos::new(0, 0),
                        },
                    ));
                }
                Ok(())
            })
        },
        || Ok(()),
    )
    .transpose()?;
    Ok(result)
}

mid_hook! {
    // In the native path r13 is the resolved country. Animation and the
    // offer loop preserve it. Null marks a GUI-only pass through both.
    UPDATE_ROUTE(ctx) -> Native = 0xdf58f5, Animate = 0xdf596d, Done = 0xdf6e9b => {
        let m = hooked_memory();
        if alerts::private(ctx.r12) || !ordered() {
            ctx.r9 = unsafe { *((m.base + WORLD) as *const usize) };
            return Exit::Native;
        }
        let manager = ctx.r12;
        let Ok(idler) = m.ptr(manager + IDLER) else { return Exit::Done };
        if idler == 0 || m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER) != Ok(manager) {
            return Exit::Done;
        }
        if PRIORITIES.lock().unwrap().is_none() {
            seed(&m, idler);
        }
        let active = panels::with_interface_session(
            |p| {
                if let Err(e) = project(&m, manager, p.root(), p.alerts.as_ref().unwrap_or(&PublishedAlerts::default())) {
                    log_once!("drawing: alert projection failed: {e}");
                }
                p.player().actor_country.is_some()
            },
            || false,
        );
        if active == Some(false) {
            return Exit::Done;
        }
        ctx.r13 = 0;
        ctx.rax = idler;
        Exit::Animate
    }
}
mid_hook! {
    OFFERS(ctx) -> Native = 0xdf5bba, Done = 0xdf6e9b => {
        ctx.rbx = unsafe { *((ctx.r12 + 0x4c78) as *const usize) };
        if ctx.r13 == 0 && ctx.rbx == 0 {
            Exit::Done
        } else {
            Exit::Native
        }
    }
}
mid_hook! {
    AFTER_OFFERS(ctx) -> Native = 0xdf5e6b, Done = 0xdf6e9b => {
        ctx.set_r14d(unsafe { *(ctx.stack_addr(0x60) as *const u32) });
        if ctx.r13 == 0 {
            Exit::Done
        } else {
            Exit::Native
        }
    }
}
replace_hook! {
    TOOLTIP_BUILD(ctx) => {
        if CREATING.get() == ctx.rcx && ctx.rcx != 0 {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}
replace_hook! {
    DYNAMIC_BUILD(ctx) => {
        if ordered() && DISPLAY.with_borrow(|d| d.manager == ctx.rcx) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

fn press(button: usize, right: bool) {
    if !ordered() {
        return;
    }
    panels::outliner::press(button, right);
    HELD.set(capture(button).map(|stamp| (stamp, right)));
}

pub(super) fn capture(button: usize) -> Option<PressStamp> {
    let binding = DISPLAY.with_borrow(|d| d.bindings.iter().find(|b| b.banner == Some(Banner(button))).map(|b| b.lifetime))?;
    world_executor().capture_press(binding)
}
mid_hook! {
    PRESS_LEFT(ctx) -> Next = 0x1593c26 => {
        ctx.rcx = ctx.rdi + 0xc8;
        press(ctx.rdi, false);
        Exit::Next
    }
}
mid_hook! {
    PRESS_RIGHT(ctx) -> Next = 0x1592e24 => {
        unsafe {
            *((ctx.rdi + 0x102) as *mut u8) = 1;
        }
        press(ctx.rdi, true);
        Exit::Next
    }
}

struct Navigation {
    stamp: PressStamp,
    action: AlertAction,
}

fn release(m: &Memory, manager: usize, button: usize, right: bool) -> Option<Navigation> {
    let (stamp, pressed_right) = HELD.take()?;
    if right != pressed_right {
        return None;
    }
    release_held(m, manager, button, right, stamp)
}

pub(super) fn gui_release(m: &Memory, idler: usize, button: usize, right: bool, stamp: PressStamp) -> Result<()> {
    let manager = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
    if let Some(request) = release_held(m, manager, button, right, stamp) {
        if right {
            // Only the GUI dismissal receiver is safe during a day.
            m.call(RIGHT.original_addr(), &[manager, button])?;
        } else {
            dispatch(m, idler, request.stamp, request.action);
        }
    }
    Ok(())
}

fn release_held(m: &Memory, manager: usize, button: usize, right: bool, stamp: PressStamp) -> Option<Navigation> {
    panels::with_interface_session(
        |p| {
            DISPLAY.with_borrow_mut(|d| {
                if d.manager != manager || !d.root?.same_context(&p.root()) {
                    return None;
                }
                let b = d.bindings.iter_mut().find(|b| b.banner == Some(Banner(button)))?;
                if !world_executor().validate_press(stamp, b.lifetime) {
                    return None;
                }
                let current = p.alerts.as_ref()?.get(b.row.slot)?;
                let window = m.ptr(manager + b.row.slot.index() * STRIDE + WINDOW).ok()?;
                if window == 0 || !b.matches(current, banner(m, window).ok()?.as_ref()) {
                    return None;
                }
                if right {
                    return Some(Navigation { stamp, action: AlertAction::None });
                }
                let action = cycle(&b.row.action, b.cursor)?;
                b.cursor = b.cursor.wrapping_add(1);
                Some(Navigation { stamp, action })
            })
        },
        || None,
    )
    .flatten()
}

fn cycle(action: &AlertAction, cursor: usize) -> Option<AlertAction> {
    use AlertAction::*;
    match action {
        CycleTradeNodes(ids) => ids.get(cursor % ids.len().max(1)).copied().map(OpenTradeNode),
        CycleCountries(tags) => tags.get(cursor % tags.len().max(1)).copied().map(Diplomacy),
        CenterProvinces(ids) => ids.get(cursor % ids.len().max(1)).copied().map(CenterProvince),
        CycleProvinces(ids) => ids.get(cursor % ids.len().max(1)).copied().map(SelectProvince),
        CycleUnits(ids) => ids.get(cursor % ids.len().max(1)).copied().map(|id| CycleUnits(Box::new([id]))),
        _ => Some(action.clone()),
    }
}

replace_hook! {
    RIGHT(ctx) => {
        if !ordered() {
            return Replace::Original;
        }
        if release(&hooked_memory(), ctx.rcx, ctx.rdx, true).is_some() {
            // The native receiver owns Shift, settings persistence and the
            // disabled-alert list. It never needs a world object.
            Replace::Original
        } else {
            Replace::Return
        }
    }
}

replace_hook! {
    LEFT(ctx) => {
        if !ordered() {
            return Replace::Original;
        }
        let m = hooked_memory();
        if let Some(request) = release(&m, ctx.rcx, ctx.rdx, false) {
            if let Ok(idler) = m.ptr(ctx.rcx + IDLER) {
                dispatch(&m, idler, request.stamp, request.action);
            }
        }
        Replace::Return
    }
}

pub(super) fn dispatch(m: &Memory, idler: usize, stamp: PressStamp, action: AlertAction) {
    if idler == 0 || !ordered() {
        return;
    }
    let _pass = panels::GuiPassGuard::enter(m, Some(idler));
    if !world_executor().validate_press(stamp, stamp.binding) {
        return;
    }
    if let Some(Err(e)) = panels::with_active_lease(|lease| navigate(m, idler, lease, action)) {
        log_once!("drawing: navigation unavailable: {e}");
    }
}

pub(super) fn prepare(m: &Memory, idler: usize) -> bool {
    if !ordered() || idler == 0 {
        return true;
    }
    let ready = panels::with_interface_session(
        |p| -> Result<()> {
            let manager = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
            if manager != 0 {
                project(m, manager, p.root(), p.alerts.as_ref().unwrap_or(&PublishedAlerts::default()))?;
            }
            Ok(())
        },
        || Ok(()),
    );
    if let Some(Err(e)) = &ready {
        log_once!("drawing: GUI publication failed: {e}");
    }
    ready == Some(Ok(()))
}

pub(super) fn open_trade(m: &Memory, idler: usize, id: alerts::TradeNodeId) -> Result<()> {
    panels::with_active_lease(|lease| panels::provinces::open_trade_node_on_gui(m, idler, lease.publication(), id)).unwrap_or(Ok(()))
}

fn navigate(m: &Memory, idler: usize, lease: &panels::PublicationLease<'_>, action: AlertAction) -> Result<()> {
    use super::{interaction, meshes::picking};
    use game::domain::mechanics::Window;
    use panels::{builders, development, governance, internal, mechanics, provinces};
    let publication = lease.publication();
    let page = |index| {
        let Some(page) = panels::CountryPageIndex::try_from_usize(index) else {
            return Ok(());
        };
        panels::open_country_page(m, idler, page)
    };
    let diplomacy = |target| panels::open_diplomacy(m, idler, target);
    let center = |id| {
        if lease.provinces().get(id).is_some() {
            picking::center(m, idler, id)?;
        }
        Ok(())
    };
    match action {
        AlertAction::OpenTradeNode(id) => open_trade(m, idler, id),
        AlertAction::CountryPage(index) => page(index.into()),
        AlertAction::MacrobuilderTab(tab) => builders::open_tab_on_gui(m, idler, u32::from(tab)),
        AlertAction::Diplomacy(tag) => diplomacy(tag),
        AlertAction::SelectProvince(id) => {
            provinces::select_province_on_gui(m, idler, publication, id)?;
            center(id)
        }
        AlertAction::CenterProvince(id) => center(id),
        AlertAction::CenterProvinces(ids) => ids.first().copied().map_or(Ok(()), center),
        AlertAction::CycleUnits(ids) => {
            let Some(&id) = ids.first() else { return Ok(()) };
            let Some(unit) = publication.map_units().iter().find(|u| u.id == id && Some(u.owner) == publication.player().actor_country) else {
                return Ok(());
            };
            panels::close_conflicting_panels(m, idler)?;
            interaction::select_map_unit(lease.root(), unit.id);
            // Outliner callback 0x12b5540 -> 0x129d0d2 uses idler slot
            // +0x278 with the unit's location ID after selection.
            picking::center(m, idler, unit.province)
        }
        AlertAction::Window(slot) => match slot.index() {
            0x1e | 0x38 => {
                page(10)?;
                internal::open_overextension(m, idler)
            }
            0x22 | 0x5c => mechanics::show(m, idler, Window::Papacy),
            0x2a => diplomacy(lease.root().viewer.seen_as()),
            0x31 | 0x32 => mechanics::show(m, idler, Window::Parliament),
            0x34 => mechanics::show_religious_reforms(m, idler),
            0x3c | 0x52 | 0x56 | 0x59 => {
                page(3)?;
                governance::open_reforms(m, idler)
            }
            0x46 | 0x62 => mechanics::show(m, idler, Window::GreatPowers),
            0x48 => {
                page(1)?;
                development::open_institutions(m, idler)
            }
            0x4a => mechanics::show_blessings(m, idler),
            0x4c | 0x4d => mechanics::open_ages_on_gui(m, idler),
            0x4e => mechanics::show(m, idler, Window::Celestial),
            0x51 => {
                page(11)?;
                internal::open_naval_doctrine(m, idler)
            }
            0x54 => builders::open_tab_on_gui(m, idler, 10),
            0x5b => mechanics::show(m, idler, Window::Empire),
            0x63 => mechanics::show(m, idler, Window::Natives),
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game::domain::ProvinceId;

    fn province_alert() -> Alert {
        Alert {
            slot: AlertSlotId::new(0x60).unwrap(),
            priority: 1,
            frame: 0x61,
            instant: GameText::empty(),
            delayed: GameText::empty(),
            flags: [0; 4],
            decoration: Default::default(),
            counts: alerts::TargetCounts { provinces: 1, ..Default::default() },
            count_text: GameText::empty(),
            action: AlertAction::SelectProvince(ProvinceId::new(183).unwrap()),
        }
    }

    #[test]
    fn both_hover_paths_take_the_bound_banner_before_its_control_name() {
        use crate::drawing::{
            publication::{Revision, SessionId, Viewer},
            tooltip::assert_projected_hover,
        };
        use eu4_harmony_core_native::{
            objects::{campaign::Tag, GuiButton},
            test_image::{Image, Object},
        };

        extern "C" fn find(_: usize, _: usize, _: usize, elements: usize) -> usize {
            Memory { base: 0 }.ptr(elements).unwrap()
        }
        let _guard = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(FIND.rva(), find as *const ());
        let m = image.memory();
        let idler = Object::new(InGameIdler::SELECTION + 8);
        let button = Object::new(GuiButton::KEY + 8).u64(0, m.at(classes::BUTTON) as u64).u8(GuiElement::VISIBLE, 1).string(SCOPE, "alert_scope");
        let window =
            Object::new(BUTTONS[0].elements + 8).u64(0, m.at(classes::WINDOW) as u64).u8(GuiWindow::OPEN, 1).u64(BUTTONS[0].elements, button.at() as u64);
        let row =
            Alert { instant: GameText::from_bytes("Paris").unwrap(), delayed: GameText::from_bytes("Siege").unwrap(), flags: [1, 1, 0, 1], ..province_alert() };
        let manager = Object::new(COUNT * STRIDE).u64(row.slot.index() * STRIDE + WINDOW, window.at() as u64);
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let root = bus
            .publish_initial(Revision::new(1), |b| {
                b.set_panels(Some(PublishedAlerts::for_test(row.clone())), None)?;
                Ok(())
            })
            .unwrap();
        let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
        idler.set(InGameIdler::MESSAGE_ICON_HOLDER, &manager.at().to_le_bytes());
        let binding = Binding { banner: Some(Banner(button.at())), lifetime: bus.next_binding_lifetime(), row, cursor: 0 };
        DISPLAY.set(Display { manager: manager.at(), root: Some(root), bindings: vec![binding] });
        assert_projected_hover(
            m,
            button.at(),
            TooltipContent { main: b"Paris".to_vec(), delayed: b"Siege".to_vec(), flags: [1, 1, 0, 1], position: GuiPos::new(0, 0) },
        );
        DISPLAY.with_borrow_mut(|d| d.bindings[0].row.instant = GameText::empty());
        assert_eq!(panels::snapshot_hover(m, panels::DisplayedObjectId::from_addr(button.at())).unwrap(), panels::SnapshotHover::Dismiss);
        DISPLAY.take();
    }

    #[test]
    fn temporary_dismissal_tracks_the_targets_even_at_constant_count() {
        let row = province_alert();
        let binding = Binding { banner: None, lifetime: BindingLifetime::new(1), row: row.clone(), cursor: 0 };
        let mut changed = row;
        changed.instant = GameText::from_vec(b"New text".to_vec()).unwrap();
        assert!(binding.matches(&changed, None));
        changed.action = AlertAction::SelectProvince(ProvinceId::new(1).unwrap());
        assert!(!binding.matches(&changed, None));
        changed.action = binding.row.action.clone();
        changed.counts.provinces = 2;
        assert!(!binding.matches(&changed, None));
    }

    #[test]
    fn cycling_wraps_and_empty_targets_are_inert() {
        let first = ProvinceId::new(1).unwrap();
        let second = ProvinceId::new(183).unwrap();
        let action = AlertAction::CycleProvinces(Box::new([first, second]));
        assert_eq!(cycle(&action, 1), Some(AlertAction::SelectProvince(second)));
        assert_eq!(cycle(&action, 2), Some(AlertAction::SelectProvince(first)));
        let centers = AlertAction::CenterProvinces(Box::new([first, second]));
        assert_eq!(cycle(&centers, 3), Some(AlertAction::CenterProvince(second)));
        assert_eq!(cycle(&AlertAction::CenterProvinces(Box::new([])), 0), None);
        assert_eq!(cycle(&AlertAction::CycleUnits(Box::new([])), 0), None);
    }

    const M: Memory = Memory { base: 0 };

    fn slot(manager: &mut [u8], index: usize, window: &[u8]) -> usize {
        let start = index * STRIDE + WINDOW;
        manager[start..start + 8].copy_from_slice(&(window.as_ptr() as usize).to_le_bytes());
        index * STRIDE + TOOLTIP
    }

    fn inline(target: &mut [u8], text: &[u8]) {
        target[game_string::CAPACITY] = game_string::INLINE as u8;
        // This buffer holds a zero-initialized MSVC short string.
        unsafe { game_string::set_inline(target.as_mut_ptr(), text) };
    }

    #[test]
    fn first_hover_gets_the_two_owned_native_strings_for_this_button_only() {
        let mut manager = vec![0u8; COUNT * STRIDE];
        let mut window = [0u8; GuiWindow::OPEN + 1];
        window[GuiWindow::OPEN] = 1;
        let at = slot(&mut manager, COUNT - 1, &window);
        inline(&mut manager[at..], b"\xa7Yabc\0tail");
        inline(&mut manager[at + game_string::OBJECT..], b"@ENG");
        manager[at + FLAGS..at + POSITION].copy_from_slice(&[1, 1, 0, 1]);
        manager[at + POSITION..at + POSITION + 4].copy_from_slice(&(-2i32).to_le_bytes());
        manager[at + POSITION + 4] = 7;
        let read = |data: &[u8]| AlertTooltips::collect(&M, data.as_ptr() as usize, |_| Ok(Some(Banner(42)))).unwrap();
        let captured = read(&manager);
        assert!(captured.enabled());
        assert!(captured.get(0).is_none());
        assert!(captured.get(43).is_none());
        inline(&mut manager[at + game_string::OBJECT..], b"@FRA");
        assert_ne!(read(&manager), captured);
        drop(manager);
        let value = captured.get(42).unwrap();
        assert_eq!(value.main, b"\xa7Yabc");
        assert_eq!(value.delayed, b"@ENG");
        assert_eq!(value.flags, [1, 1, 0, 1]);
        assert_eq!(value.position, GuiPos::new(-2, 7));
    }

    #[test]
    fn title_preparation_rotates_through_visible_main_strings_only() {
        let mut data = vec![0u8; COUNT * STRIDE];
        let mut window = [0u8; GuiWindow::OPEN + 1];
        window[GuiWindow::OPEN] = 1;
        for (index, text) in [b"one", b"two"].into_iter().enumerate() {
            let at = slot(&mut data, index, &window);
            inline(&mut data[at..], text);
            inline(&mut data[at + game_string::OBJECT..], b"delayed");
        }
        let captured = AlertTooltips::collect(&M, data.as_ptr() as usize, |_| Ok(Some(Banner(42)))).unwrap();
        assert!(captured.titles(1).eq([b"two", b"one"]));
        assert!(captured.titles(2).eq([b"one", b"two"]));
        assert!(AlertTooltips::default().titles(1).next().is_none());
    }

    #[test]
    fn hidden_dead_dynamic_and_position_dependent_slots_do_not_resolve_a_button() {
        let mut data = vec![0u8; COUNT * STRIDE];
        let mut visible = [0u8; GuiWindow::OPEN + 1];
        visible[GuiWindow::OPEN] = 1;
        let hidden = [0u8; GuiWindow::OPEN + 1];
        let mut dead = visible;
        dead[GuiWindow::DEAD] = 1;
        slot(&mut data, 0, &hidden);
        slot(&mut data, 1, &dead);
        slot(&mut data, DYNAMIC, &visible);
        let positioned = slot(&mut data, 2, &visible);
        data[positioned + FLAGS + 2] = 1;
        let captured = AlertTooltips::collect(&M, data.as_ptr() as usize, |_| panic!("unexpected button lookup")).unwrap();
        assert!(captured.entries.is_empty());
        assert!(captured.enabled());
        let missing = AlertTooltips::default();
        assert!(!missing.enabled());
        assert!(missing.unchanged(&M, 0));
    }

    #[test]
    fn rebuilding_the_window_invalidates_the_binding_even_with_identical_text() {
        let mut data = vec![0u8; COUNT * STRIDE];
        let mut window = [0u8; GuiWindow::OPEN + 1];
        window[GuiWindow::OPEN] = 1;
        let at = slot(&mut data, 0, &window);
        inline(&mut data[at..], b"Alert");
        let read = |button: Option<usize>| AlertTooltips::collect(&M, data.as_ptr() as usize, |_| Ok(button.map(Banner))).unwrap();
        let old = read(Some(1));
        let new = read(Some(2));
        assert_ne!(old, new);
        assert_eq!(old.get(1), new.get(2));
        assert!(new.get(1).is_none());
        assert!(read(None).entries.is_empty());
    }
}
