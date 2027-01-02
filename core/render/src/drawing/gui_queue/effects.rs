//! Capture native navigation in call order. Only the GUI touches the windows.
use super::*;
use crate::drawing::{
    interaction,
    publication::{MessageGuiEffect as Effect, SelectionTarget, WritebackKind},
    sim_loop::{self, selection},
};
use eu4_harmony_core_native::layout::NativeObject;
use eu4_harmony_core_native::objects::camera::functions::{LOOK_AT_POSITION, LOOK_AT_PROVINCE};
use eu4_harmony_core_world::{commands::CommandTicket, domain::mechanics::Window};
use panels::{CountryPageIndex, HostWindowId, Publication};
use std::cell::RefCell;

enum Target {
    Page(usize),
    Toggle(Window),
}
struct Panel {
    table: usize,
    copy: usize,
    call: usize,
    target: Target,
}
const PANELS: [Panel; 17] = [
    Panel { table: 0x1cc1a00, copy: 0x8d2d50, call: 0x8d2d30, target: Target::Page(0) },
    Panel { table: 0x1cc19d0, copy: 0x8d2d00, call: 0x8d2ce0, target: Target::Page(1) },
    Panel { table: 0x1cc19a0, copy: 0x8d2cb0, call: 0x8d2c90, target: Target::Page(2) },
    Panel { table: 0x1cc1c70, copy: 0x8d2c60, call: 0x8d2c40, target: Target::Page(3) },
    Panel { table: 0x1cc1c40, copy: 0x8d2c10, call: 0x8d2bf0, target: Target::Page(4) },
    Panel { table: 0x1cc1c10, copy: 0x8d2bc0, call: 0x8d2ba0, target: Target::Page(5) },
    Panel { table: 0x1cc1be0, copy: 0x8d2b70, call: 0x42f2e0, target: Target::Page(6) },
    Panel { table: 0x1c56b78, copy: 0x42f300, call: 0x42f2e0, target: Target::Page(6) },
    Panel { table: 0x1cc1bb0, copy: 0x8d2b40, call: 0x8d2b20, target: Target::Page(7) },
    Panel { table: 0x1cc1b80, copy: 0x8d2af0, call: 0x8d2ad0, target: Target::Page(8) },
    Panel { table: 0x1cc1b50, copy: 0x8d2aa0, call: 0x8d2a80, target: Target::Page(9) },
    Panel { table: 0x1cc1b20, copy: 0x8d2a50, call: 0x8d2a30, target: Target::Page(10) },
    Panel { table: 0x1cc1af0, copy: 0x8d2a00, call: 0x8d29e0, target: Target::Page(11) },
    Panel { table: 0x1cc1ac0, copy: 0x8d29b0, call: 0x8d2990, target: Target::Page(12) },
    Panel { table: 0x1cc1a90, copy: 0x8d2960, call: 0x8d2940, target: Target::Page(13) },
    Panel { table: 0x1cc1a60, copy: 0x8d2910, call: 0x8d28f0, target: Target::Toggle(Window::Papacy) },
    Panel { table: 0x1cc1a30, copy: 0x8d28c0, call: 0x8d2860, target: Target::Toggle(Window::Empire) },
];

#[derive(Default)]
struct Capture {
    effects: Vec<Effect>,
    posted: Option<CommandTicket>,
    mode: bool,
}
thread_local! {static SIM_MESSAGE_EFFECTS:RefCell<Option<Capture>>=const{RefCell::new(None)};}
pub(in crate::drawing) fn active() -> bool {
    SIM_MESSAGE_EFFECTS.with_borrow(Option::is_some)
}
pub(in crate::drawing) fn record(effect: Effect) -> bool {
    SIM_MESSAGE_EFFECTS.with_borrow_mut(|slot| {
        if let Some(capture) = slot {
            capture.effects.push(effect);
            true
        } else {
            false
        }
    })
}
pub(in crate::drawing) fn posted(ticket: CommandTicket) {
    SIM_MESSAGE_EFFECTS.with_borrow_mut(|slot| slot.as_mut().unwrap().posted = Some(ticket));
}
pub(in crate::drawing) fn map_mode() {
    SIM_MESSAGE_EFFECTS.with_borrow_mut(|slot| {
        if let Some(c) = slot {
            c.mode = true
        }
    });
}
pub(in crate::drawing) struct Outcome {
    pub kind: WritebackKind,
    pub posted: Option<CommandTicket>,
    pub mode: bool,
    pub selection: bool,
}
pub(super) fn result(window: Option<HostWindowId>, keep: bool, effects: Vec<Effect>) -> Outcome {
    let selection = effects.iter().any(|effect| matches!(effect, Effect::Selection(_)));
    Outcome { kind: WritebackKind::MessageAction { close_window: window.filter(|_| !keep), effects: effects.into() }, posted: None, mode: false, selection }
}
pub(super) fn invoke(m: &Memory, idler: usize, window: Option<HostWindowId>, msg: usize, object: usize) -> Result<Outcome> {
    let table = m.ptr(object)?;
    if let Some(panel) = PANELS.iter().find(|p| m.at(p.table) == table) {
        let effect = match panel.target {
            Target::Page(index) => Effect::OpenCountryPage(CountryPageIndex::try_from_usize(index).ok_or("invalid message page")?),
            Target::Toggle(window) => Effect::ToggleMechanic(window),
        };
        return Ok(result(window, true, vec![effect]));
    }
    capture_action(m, idler, window, object, &[object, msg])
}

pub(super) fn invoke_country(m: &Memory, idler: usize, object: usize) -> Result<Outcome> {
    capture_action(m, idler, None, object, &[object])
}

fn capture_action(m: &Memory, idler: usize, window: Option<HostWindowId>, object: usize, args: &[usize]) -> Result<Outcome> {
    let call = m.vslot(object, 0x10)?;
    sim_loop::with_scoped_native_selection(m, idler, || {
        let _scope = messages::Scope::enter(&SIM_MESSAGE_EFFECTS, Capture::default());
        let keep = m.call(call, args)? as u8 != 0;
        let capture = SIM_MESSAGE_EFFECTS.take().unwrap();
        let mut out = result(window, keep, capture.effects);
        out.posted = capture.posted;
        out.mode = capture.mode;
        Ok(out)
    })
}

fn clear(m: &Memory) {
    let _ = selection::clear_active(m);
    sim_loop::queue_selection(SelectionTarget::Cleared);
}
pub(in crate::drawing) fn close_map(m: &Memory) -> bool {
    if !active() {
        return false;
    }
    clear(m);
    record(Effect::CloseMapViews)
}
replace_hook! {
    SIEGE(ctx) => {
        if !record(Effect::CloseSiegeView) {
            return Replace::Original;
        }
        ctx.rax = 0;
        Replace::Return
    }
}
replace_hook! {
    DESELECT(ctx) => {
        if !active() {
            return Replace::Original;
        }
        let m = hooked_memory();
        if ctx.rdx == 0 {
            clear(&m);
        } else if selection::remove_active(&m, ctx.rdx).unwrap_or(false) {
            sim_loop::queue_selection(SelectionTarget::Cleared);
            for item in selection::remaining().unwrap_or_default() {
                if let Some(target) = interaction::selection_target(&m, item) {
                    sim_loop::queue_selection(target);
                }
            }
        }
        ctx.rax = 0;
        Replace::Return
    }
}
replace_hook! {
    SELECT(ctx) => {
        if !active() {
            return Replace::Original;
        }
        let m = hooked_memory();
        if selection::add_active(&m, ctx.rdx).unwrap_or(false) {
            if let Some(target) = interaction::selection_target(&m, ctx.rdx) {
                sim_loop::queue_selection(target);
            }
        }
        ctx.rax = 0;
        Replace::Return
    }
}
replace_hook! {
    PROVINCE(ctx) => {
        if !active() {
            if crate::drawing::on_sim() && panels::ordered_mode() {
                let m = hooked_memory();
                if ctx.rdx != 0 && m.i32(ctx.rdx + 0x20).unwrap_or(0) > 0 {
                    if let Ok(packed) = m.ptr(ctx.rdx + 0x28).and_then(|g| m.u32(g + 0x7c)) {
                        let order = eu4_harmony_core_native::objects::camera::CameraOrder::LookAt {
                            x: i32::from(packed as i16),
                            y: i32::from((packed >> 16) as i16),
                            settle: false,
                        };
                        let _ = crate::drawing::camera_sync::submit_camera_order(&m, order);
                    }
                }
                return Replace::Return;
            }
            return Replace::Original;
        }
        let m = hooked_memory();
        if ctx.rdx != 0 && m.i32(ctx.rdx + 0x20).unwrap_or(0) > 0 {
            if let Ok(packed) = m.ptr(ctx.rdx + 0x28).and_then(|g| m.u32(g + 0x7c)) {
                record(Effect::LookAt { x: i32::from(packed as i16), y: i32::from((packed >> 16) as i16) });
            }
        }
        Replace::Return
    }
}
replace_hook! {
    POSITION(ctx) => {
        if !record(Effect::LookAt { x: ctx.edx() as i32, y: ctx.r8d() as i32 }) {
            if crate::drawing::on_sim() && panels::ordered_mode() {
                let m = hooked_memory();
                let order = eu4_harmony_core_native::objects::camera::CameraOrder::LookAt {
                    x: ctx.edx() as i32,
                    y: ctx.r8d() as i32,
                    settle: false,
                };
                let _ = crate::drawing::camera_sync::submit_camera_order(&m, order);
                return Replace::Return;
            }
            return Replace::Original;
        }
        Replace::Return
    }
}

pub(in crate::drawing) fn dismiss(m: &Memory, idler: usize) -> Result<()> {
    for window in panels::dialogs::open_popup_dialogs(m, InGameIdler::from_addr(idler).ok_or("missing idler")?)? {
        if m.call(window.vslot(m, 0x30)?, &[window.addr()])? as u8 != 0 {
            m.call(window.vslot(m, 0x28)?, &[window.addr()])?;
            break;
        }
    }
    Ok(())
}
pub(in crate::drawing) fn replay(m: &Memory, idler: usize, p: &Publication, close: Option<HostWindowId>, effects: &[Effect]) -> Result<()> {
    for &effect in effects {
        match effect {
            Effect::Selection(target) => interaction::apply_selection(m, idler, p, target)?,
            Effect::CloseMapViews => {
                panels::provinces::close_all_on_gui(m, idler)?;
                panels::builders::close_all_on_gui(m, idler)?;
                panels::close_extension_panels();
            }
            Effect::DismissPanelDialog => dismiss(m, idler)?,
            Effect::CloseSiegeView => panels::provinces::close_siege(m, idler)?,
            Effect::OpenCountryPage(page) => panels::open_country_page(m, idler, page)?,
            Effect::ToggleMechanic(window) => panels::mechanics::toggle(m, idler, window)?,
            Effect::Navigate(nav) => panels::dialogs::messages::navigate(m, idler, p.root(), nav)?,
            Effect::LookAt { x, y } => {
                LOOK_AT_POSITION.call(m, [idler, x as usize, y as usize])?;
            }
        }
    }
    if let Some(window) = close.filter(|&w| stored::live(w, p.root())) {
        m.write(window.addr() + 0x114, &[1])?;
        panels::scene_changed();
    }
    Ok(())
}
pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::replace_hook(0x829820, "40 53 48 83 ec 20 48 8b 99 b8 11 00 00 48 85 db", "Capture siege closure", &SIEGE),
        Point::replace_hook(0x817fc0, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "Capture deselection", &DESELECT),
        Point::replace_hook(0x8181d0, "48 85 d2 74 49 53 48 83 ec 20 48 89 74 24 30", "Capture selection", &SELECT),
        Point::replace_hook(LOOK_AT_PROVINCE, "48 83 ec 38 83 7a 20 00 0f 8e a9 00 00 00 48 8b 42 28", "Capture province camera destination", &PROVINCE)
            .uses(&[0x20, 0x28]),
        Point::replace_hook(LOOK_AT_POSITION, "48 83 ec 38 4c 8b 91 00 12 00 00 44 8b ca", "Capture camera destination", &POSITION),
        Point::keep(
            0x830168,
            "48 8b 5e 78 48 85 db 74 24 48 8b 0b 48 8b 01 ff 50 30 84 c0 75 0e 48 8b 43 10 48 8b d8 48 85 c0 75 e7 eb 09 48 8b 0b 48 8b 01 ff 50 28",
            "Dismiss the first matching window",
        )
        .uses(&[0x78, 0x30, 0x28]),
    ];
    for panel in PANELS {
        points.push(Point::method(panel.table, 0, panel.copy, "Copy a panel action"));
        points.push(Point::method(panel.table, 0x10, panel.call, "Open a panel from a message"));
    }
    points
}
