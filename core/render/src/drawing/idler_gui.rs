//! Per-frame non-panel GUI duties from `CInGameIdler::Update` (`0x8137c0`)
//! that must continue running on the GUI thread when simulation is offloaded.
//!
//! Covers:
//! - `CMinimapPanel::Update` (`0x1249590`, called at `0x8143b0`): zeroes or
//!   pulses `custom_mapmode_overlay` opacity (`vslot +0x2d8`) and keeps
//!   `ledger_button` input enabled in single-player sessions.
//! - Right-side message icon list maintenance (`0x8145c8..0x814ad3`): stops
//!   completed `new_flash` animations, reaps dismissed or expired icons from
//!   `idler + 0x4b8`, rebuilds `message_list` when `idler + 0x4d0` is dirty,
//!   and refreshes the outliner's bottom margin (`0x820ea0`).
//! - Pure-GUI message log, chat aging, hotkey-assignment banner, shortcut
//!   picker, and open in-game `menu_panel` button states (`0x814b06`,
//!   `0x814b1a`, `0x81595b`, `0x816437`, `0x81645a`, `0x8164ac..0x8165e6`).
use super::{
    panels::{
        self,
        builders::{HUD_ROOT, MINIMAP_ROOT},
    },
    APP, IDLER_FRAME_INTERVAL,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, game_heap, game_string,
    memory::Memory,
    objects::{
        campaign::{classes as campaign_classes, Tag},
        gui::{
            diplomacy_page,
            functions::{FIND_BUTTON, FIND_ICON},
            window_gui,
        },
        ArmyPanel, GuiButton, GuiElement, GuiListBox, GuiListEntry, GuiWindow, InGameIdler, MessageWindow, SubwindowEntry, UnitView,
    },
    points::{GameFunction, Point},
};
use std::cell::Cell;

const MINIMAP_FLAGS: usize = 0x78c;
const MINIMAP_EDITING_BIT: u8 = 0x10;
const MINIMAP_PULSE_PHASE: usize = 0x7a8;

const SET_ALPHA_SLOT: usize = 0x2d8;
const ICON_SPRITE_NODE: usize = 0x168;
const BUTTON_PRIMARY_SPRITE: usize = 0x290;
const IMAGE_ALPHA_OFFSET: usize = 0x1e4;

const SHIELD_GLOW_DEFINE: usize = 0x233ea8c;
const WALL_CLOCK: usize = 0x23494a8;
const WALL_CLOCK_SECONDS_SLOT: usize = 0x28;
const TOPBAR_GLOW_START: usize = 0x638;
const TOPBAR_WINDOW: usize = 0x658;
const IDLER_COUNTRY_PAGES_END: usize = 0x1118;
const DIPLO_TAB_INDEX: usize = 4;
const DIPLO_GLOW_START: usize = 0xe08;
const IDLER_PROVINCE_MANAGER: usize = 0x1220;
const PROVINCE_MANAGER_VIEW: usize = 0x10;
const PROVINCE_VIEW_ROOT: usize = 0xa0;
const IDLER_SELECTION_VIEW: usize = 0x5ba0;
const UNIT_VIEW_SINGLE_PANEL: usize = 0x18;
const EMPTY_PLOT_ALPHA_FLOOR: f32 = f32::from_bits(0x3e4c_cccd);
const EMPTY_PLOT_ALPHA_RATE: f32 = 0.75_f32;
const UPGRADE_PLOT_ALPHA_FLOOR: f32 = f32::from_bits(0x3f0c_cccd);
const UPGRADE_PLOT_ALPHA_RATE: f32 = 0.3_f32;

const APP_FRAME_ELAPSED: usize = 0x318;
const APP_TARGET_DT_SLOT: usize = 0x78;

const MESSAGE_ICONS_HEAD: usize = 0x4b8;
const MESSAGE_ICONS_TAIL: usize = 0x4c0;
const MESSAGE_ICONS_COUNT: usize = 0x4c8;
const MESSAGE_ICONS_LOCKED: usize = 0x4cc;
const MESSAGE_ICONS_DIRTY: usize = 0x4d0;
const ICON_ENTRY: usize = 0x38;
const ICON_ROW_WINDOW: usize = 0x40;
const ICON_DATE: usize = 0x1cc;
const ICON_ANIM_SLOT: usize = 0x360;
const ICON_STOP_ANIM_SLOT: usize = 0x2f8;
const ANIM_ACTIVE: usize = 0x224;
const LIST_ADD_SLOT: usize = 0x20;
const LIST_CLEAR_SLOT: usize = 0x48;
const ENTRY_SHOW_SLOT: usize = 0x50;
const ENTRY_HIDE_SLOT: usize = 0x60;
const DIALOG_EXPIRE_SLOT: usize = 0x58;

const IDLER_GUI_MANAGER: usize = 0x58;
const HOTKEY_ASSIGN_STATE: usize = 0x230;
const IDLER_HOTKEY_BANNER: usize = 0x10d8;
const WINDOW_GUI_RAISE_SLOT: usize = 0x110;
const IDLER_MESSAGE_LOG: usize = 0x12d0;
const IDLER_CHAT: usize = 0x13e8;
const IDLER_TIMER: usize = 0x11e8;
const IDLER_SCENE: usize = 0x11c0;
const IDLER_OUTLINER: usize = 0x1418;
const IDLER_SHORTCUT_PICKER: usize = 0x1460;
const IDLER_SHORTCUT_PICKER_WIN: usize = 0x1468;
const SHORTCUT_PICKER_STEP_SLOT: usize = 0x18;

const UPDATE_OUTLINER_MAX_HEIGHT: GameFunction<1> = GameFunction::at(0x820ea0);
const TRIM_MESSAGE_LOG: GameFunction<1> = GameFunction::at(0x1241ed0);
const POLL_MESSAGE_LOG_FILTERS: GameFunction<1> = GameFunction::at(0x12421e0);
const AGE_CHAT_LIST: GameFunction<1> = GameFunction::at(0x82a100);
const HOTKEY_ASSIGNING: GameFunction<1> = GameFunction::at(0x802420);

const MAX_SUBWINDOWS: usize = 1024;
const MAX_MESSAGE_ICONS: usize = 1024;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x12495d0, "f6 86 8c 07 00 00 10 0f 84 8d 00 00 00 48 8b be 20 07 00 00", "Minimap shortcut customization flag and window").uses(&[
            MINIMAP_FLAGS,
            MINIMAP_EDITING_BIT as usize,
            MINIMAP_ROOT,
        ]),
        Point::keep(0x12496af, "49 8b 06 48 8b b8 d8 02 00 00 84 db 74 6a f2 0f 10 86 a8 07 00 00", "Minimap overlay alpha setter and pulse phase")
            .uses(&[SET_ALPHA_SLOT, MINIMAP_PULSE_PHASE]),
        Point::keep(0x1249727, "0f 57 c9 49 8b ce ff d7 48 c7 86 a8 07 00 00 00 00 00 00", "Reset minimap overlay alpha and pulse phase")
            .uses(&[MINIMAP_PULSE_PHASE]),
        Point::keep(0x814ad3, "e8 c8 c3 00 00 49 8b 8d 18 14 00 00", "Refresh outliner height limit above message window").uses(&[IDLER_OUTLINER]),
        Point::keep(UPDATE_OUTLINER_MAX_HEIGHT, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41 56 41 57", "Compute outliner height limit"),
        Point::keep(0x814b06, "49 8b 8d d0 12 00 00 48 85 c9 74 05 e8 b9 d3 a2 00", "Trim message log and age chat rows").uses(&[IDLER_MESSAGE_LOG]),
        Point::keep(TRIM_MESSAGE_LOG, "40 55 48 83 ec 30 48 83 79 70 00 48 8b e9", "Trim message log history"),
        Point::keep(POLL_MESSAGE_LOG_FILTERS, "40 53 48 83 ec 20 48 8b 51 78 32 c0 45 33 c9 c6 41 59 00", "Poll message log category checkboxes"),
        Point::keep(AGE_CHAT_LIST, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 40", "Expire aged chat overlay rows"),
        Point::keep(0x81595b, "49 8b 95 d8 10 00 00 4c 8b 42 30 49 8b 4d 58 48 81 c1 30 02 00 00 e8 aa ca fe ff", "Toggle hotkey assignment banner").uses(&[
            IDLER_HOTKEY_BANNER,
            GuiWindow::GUI,
            IDLER_GUI_MANAGER,
            HOTKEY_ASSIGN_STATE,
        ]),
        Point::keep(HOTKEY_ASSIGNING, "80 39 00 74 10 48 83 79 18 00 74 09 80 79 01 00 75 03 b0 01 c3", "Check active hotkey assignment"),
        Point::keep(
            0x816437,
            "49 8b 8d d0 12 00 00 48 85 c9 74 05 e8 98 bd a2 00 49 8b 8d 28 14 00 00 48 85 c9 74 06 48 8b 01 ff 50 18 49 8d 8d 60 14 00 00 48 8b 01 ff 50 18",
            "Poll message log filters and inline shortcut picker",
        )
        .uses(&[IDLER_MESSAGE_LOG, IDLER_SHORTCUT_PICKER, SHORTCUT_PICKER_STEP_SLOT]),
        Point::keep(0x1435470, "66 0f 6e 35 14 96 f0 00", "Read shield glow amplitude define").uses(&[SHIELD_GLOW_DEFINE]),
        Point::keep(
            0x14356ce,
            "48 8b 99 d8 02 00 00 48 8b 0d cc 3d f1 00 48 8b 11 ff 52 28 f2 41 0f 5c 86 38 06 00 00",
            "Pulse topbar shield glow from wall-clock elapsed time",
        )
        .uses(&[SET_ALPHA_SLOT, WALL_CLOCK, WALL_CLOCK_SECONDS_SLOT, TOPBAR_GLOW_START]),
        Point::keep(
            0xefa33c,
            "48 8b 98 d8 02 00 00 48 8b 0d 5e f1 44 01 48 8b 01 ff 50 28 f2 41 0f 5c 86 08 0e 00 00",
            "Pulse diplomacy shield glow from wall-clock elapsed time",
        )
        .uses(&[SET_ALPHA_SLOT, WALL_CLOCK, WALL_CLOCK_SECONDS_SLOT, DIPLO_GLOW_START]),
        Point::keep(0x138a1a9, "f3 0f 10 81 10 03 00 00 f3 0f 59 05 fb 73 a3 00 80 be 6c 02 00 00 00", "Pulse empty building plot canbuild opacity")
            .uses(&[IDLER_FRAME_INTERVAL]),
        Point::keep(0x138cbe2, "f3 0f 10 82 10 03 00 00 f3 0f 59 05 66 49 a3 00 80 bf bc 02 00 00 00", "Pulse built building upgrade canbuild opacity")
            .uses(&[IDLER_FRAME_INTERVAL]),
        Point::keep(0x136f329, "0f 10 80 10 03 00 00 f3 0f 59 05 7c 22 a5 00 75 07 0f 57 05 4f 33 a5 00", "Pulse province bad_religion_icon opacity")
            .uses(&[IDLER_FRAME_INTERVAL]),
        Point::keep(0x146888f, "0f 10 81 10 03 00 00 f3 0f 59 05 16 8d 95 00 80 be e4 0a 00 00 00", "Pulse unit card no_leader_glow_button opacity")
            .uses(&[IDLER_FRAME_INTERVAL]),
    ]
}

fn find_subwindow(m: &Memory, root: usize, target: &[u8]) -> Result<Option<GuiWindow>> {
    let Some(win) = GuiWindow::from_addr(root) else { return Ok(None) };
    if win.dead(m)? {
        return Ok(None);
    }
    let (begin, end) = win.subwindows().bounds(m)?;
    if begin == 0 || end < begin || !(end - begin).is_multiple_of(SubwindowEntry::SIZE) {
        return Ok(None);
    }
    let count = ((end - begin) / SubwindowEntry::SIZE).min(MAX_SUBWINDOWS);
    for i in 0..count {
        let Some(entry) = SubwindowEntry::from_addr(begin + i * SubwindowEntry::SIZE) else { continue };
        if entry.name().read(m)? == target {
            if let Some(sub) = entry.window(m)? {
                if !sub.dead(m)? {
                    return Ok(Some(sub));
                }
            }
        }
    }
    Ok(None)
}

fn minimap_pulse_step(m: &Memory, idler: usize) -> f64 {
    if m.base != 0 {
        if let Ok(app) = m.ptr(m.at(APP)) {
            if app != 0 {
                if let (Ok(raw_num), Ok(slot)) = (m.u64(app + APP_FRAME_ELAPSED), m.vslot(app, APP_TARGET_DT_SLOT)) {
                    let num = f64::from_bits(raw_num);
                    let den_fn: unsafe extern "C" fn(usize) -> f32 = unsafe { std::mem::transmute(slot) };
                    let den = f64::from(unsafe { den_fn(app) });
                    if num.is_finite() && den.is_finite() && den > 0.0 {
                        let ratio = ((num * 100.0) / (den * 100.0)) as f32;
                        return f64::from(ratio * 0.35_f32);
                    }
                }
            }
        }
    }
    let dt = m.u32(idler + IDLER_FRAME_INTERVAL).map(f32::from_bits).unwrap_or(0.0);
    if dt.is_finite() && dt > 0.0 {
        f64::from(dt.clamp(0.0, 0.1) * 21.0_f32)
    } else {
        0.0
    }
}

fn sync_minimap(m: &Memory, idler: usize) -> Result<bool> {
    let minimap = m.ptr(idler + InGameIdler::MINIMAP)?;
    if minimap == 0 {
        return Ok(false);
    }
    let root = m.ptr(minimap + MINIMAP_ROOT)?;
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 {
        return Ok(false);
    }
    let mut changed = false;
    let overlay = FIND_BUTTON.call(m, [root, c"custom_mapmode_overlay".as_ptr() as usize])?;
    if overlay != 0 {
        let editing = (m.u8(minimap + MINIMAP_FLAGS)? & MINIMAP_EDITING_BIT) != 0
            && find_subwindow(m, root, b"mapmode_list_window")?.is_some_and(|w| w.open(m).unwrap_or(false));
        let target_alpha = if editing {
            let raw = f64::from_bits(m.u64(minimap + MINIMAP_PULSE_PHASE)?);
            let phase = if raw.is_finite() { raw } else { 0.0 };
            let next = phase + minimap_pulse_step(m, idler);
            m.write(minimap + MINIMAP_PULSE_PHASE, &next.to_bits().to_le_bytes())?;
            phase.sin() as f32
        } else {
            if m.u64(minimap + MINIMAP_PULSE_PHASE)? != 0 {
                m.write(minimap + MINIMAP_PULSE_PHASE, &0u64.to_le_bytes())?;
            }
            0.0_f32
        };
        let sprite_node = m.ptr(overlay + BUTTON_PRIMARY_SPRITE)?;
        let current_bits = if sprite_node != 0 { m.u32(sprite_node + IMAGE_ALPHA_OFFSET).ok() } else { None };
        if current_bits != Some(target_alpha.to_bits()) {
            let slot = m.vslot(overlay, SET_ALPHA_SLOT)?;
            if slot != 0 {
                let set_alpha: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(slot) };
                unsafe { set_alpha(overlay, target_alpha) };
                changed = true;
            }
        }
    }
    let ledger = FIND_BUTTON.call(m, [root, c"ledger_button".as_ptr() as usize])?;
    if ledger != 0 && m.i32(ledger + GuiButton::STATE)? == GuiButton::STATE_DISABLED {
        let enable = m.vslot(ledger, GuiElement::ENABLE_INPUT)?;
        if enable != 0 {
            m.call(enable, &[ledger])?;
            changed = true;
        }
    }
    Ok(changed)
}

fn find_message_list(m: &Memory, hud: usize) -> Result<usize> {
    let Some(container) = find_subwindow(m, hud, b"message_window_container")? else { return Ok(0) };
    let Some(window) = find_subwindow(m, container.addr(), b"message_window")? else { return Ok(0) };
    let slot = m.vslot(window.addr(), GuiWindow::FIND_LIST_BOX)?;
    if slot == 0 {
        return Ok(0);
    }
    game_string::with_string(m, b"message_list", |s| m.call(slot, &[window.addr(), s]))
}

thread_local! {
    static LAST_SYNCED_MESSAGE_BATCH: Cell<Option<(usize, i32, u64)>> = const { Cell::new(None) };
}

pub(in crate::drawing) fn reset_message_icon_sync() {
    LAST_SYNCED_MESSAGE_BATCH.set(None);
}

fn sync_message_icons(m: &Memory, idler: usize) -> Result<bool> {
    let today = panels::with_interface_session(|p| p.time().date.raw(), || i32::MIN);
    let effective_today = match (today, super::gui_queue::earliest_pending_dispatch_date()) {
        (Some(d), Some(pending)) if d >= pending => LAST_SYNCED_MESSAGE_BATCH.get().filter(|(i, _, _)| *i == idler).map(|(_, prev, _)| prev.min(d)),
        (d, _) => d,
    };
    let mut changed = false;
    if let Some(target_date) = effective_today {
        let keep_seq = LAST_SYNCED_MESSAGE_BATCH.get().filter(|(i, d, _)| *i == idler && *d == target_date).map_or(0, |(_, _, seq)| seq);
        changed |= advance_message_icons_before_dispatch(m, idler, target_date, keep_seq)?;
    }
    changed |= sync_message_icons_at(m, idler, effective_today)?;
    Ok(changed)
}

fn any_icon_expires_before(m: &Memory, idler: usize, next_date: i32) -> Result<bool> {
    let mut node = m.ptr(idler + MESSAGE_ICONS_HEAD)?;
    let mut steps = 0usize;
    while node != 0 && steps < MAX_MESSAGE_ICONS {
        steps += 1;
        let icon = m.ptr(node)?;
        node = m.ptr(node + 0x10)?;
        if icon != 0 && m.i32(icon + ICON_DATE).is_ok_and(|d| d < next_date) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Steps the right-side message icon list across `CSession::Update` batch
/// boundaries and elapsed simulation days up to `(target_date, batch_seq)`,
/// preserving vanilla `0x8148c5`'s per-frame layout and expiry sequence.
pub(in crate::drawing) fn advance_message_icons_before_dispatch(m: &Memory, idler: usize, target_date: i32, batch_seq: u64) -> Result<bool> {
    let mut changed = false;
    match LAST_SYNCED_MESSAGE_BATCH.get() {
        Some((prev_idler, prev_date, prev_seq)) if prev_idler == idler => {
            if target_date > prev_date {
                changed |= sync_message_icons_at(m, idler, Some(prev_date))?;
                if target_date > prev_date.saturating_add(24) && any_icon_expires_before(m, idler, target_date)? {
                    let mut day = prev_date.saturating_add(24);
                    while day < target_date {
                        if any_icon_expires_before(m, idler, day)? {
                            changed |= sync_message_icons_at(m, idler, Some(day))?;
                        }
                        day = day.saturating_add(24);
                    }
                }
                LAST_SYNCED_MESSAGE_BATCH.set(Some((idler, target_date, batch_seq)));
            } else if target_date == prev_date && batch_seq != prev_seq {
                changed |= sync_message_icons_at(m, idler, Some(prev_date))?;
                LAST_SYNCED_MESSAGE_BATCH.set(Some((idler, target_date, batch_seq)));
            }
        }
        _ => {
            LAST_SYNCED_MESSAGE_BATCH.set(Some((idler, target_date, batch_seq)));
        }
    }
    Ok(changed)
}

fn sync_message_icons_at(m: &Memory, idler: usize, today: Option<i32>) -> Result<bool> {
    let hud = m.ptr(idler + HUD_ROOT)?;
    if hud == 0 || m.u8(hud + GuiWindow::DEAD)? != 0 {
        return Ok(false);
    }
    let mut changed = false;
    let head = m.ptr(idler + MESSAGE_ICONS_HEAD)?;
    let dirty = m.u8(idler + MESSAGE_ICONS_DIRTY)? != 0;
    if head != 0 || dirty {
        let list = find_message_list(m, hud)?;
        let mut node = head;
        let mut steps = 0usize;
        while node != 0 && steps < MAX_MESSAGE_ICONS {
            steps += 1;
            let icon = m.ptr(node)?;
            let next_node = m.ptr(node + 0x10)?;
            if icon == 0 {
                node = next_node;
                continue;
            }
            let row_win = m.ptr(icon + ICON_ROW_WINDOW)?;
            if row_win != 0 {
                let flash = FIND_ICON.call(m, [row_win, c"new_flash".as_ptr() as usize])?;
                if flash != 0 {
                    let anim = m.call(m.vslot(flash, ICON_ANIM_SLOT)?, &[flash])?;
                    if anim != 0 && m.u8(anim + ANIM_ACTIVE)? == 0 {
                        let was_shown = icon_shown(m, flash);
                        m.call(m.vslot(flash, ICON_STOP_ANIM_SLOT)?, &[flash])?;
                        if was_shown {
                            changed = true;
                        }
                    }
                }
            }
            let done = m.u8(icon + MessageWindow::CLOSING)? != 0;
            let expired = !done && today.is_some_and(|d| m.i32(icon + ICON_DATE).unwrap_or(d) < d);
            if row_win == 0 || done || expired {
                if expired && row_win != 0 {
                    let stored = m.ptr(icon + MessageWindow::POPUP)?;
                    if stored != 0 {
                        m.call(m.vslot(stored, DIALOG_EXPIRE_SLOT)?, &[stored])?;
                    }
                }
                if m.u8(idler + MESSAGE_ICONS_LOCKED)? != 0 {
                    m.write(node + 0x18, &[1])?;
                } else {
                    let prev = m.ptr(node + 8)?;
                    if prev != 0 {
                        m.write(prev + 0x10, &next_node.to_le_bytes())?;
                    }
                    if next_node != 0 {
                        m.write(next_node + 8, &prev.to_le_bytes())?;
                    }
                    if m.ptr(idler + MESSAGE_ICONS_HEAD)? == node {
                        m.write(idler + MESSAGE_ICONS_HEAD, &next_node.to_le_bytes())?;
                    }
                    if m.ptr(idler + MESSAGE_ICONS_TAIL)? == node {
                        m.write(idler + MESSAGE_ICONS_TAIL, &prev.to_le_bytes())?;
                    }
                    game_heap::delete(m, node, 0x20)?;
                    let count = m.i32(idler + MESSAGE_ICONS_COUNT)?.saturating_sub(1);
                    m.write(idler + MESSAGE_ICONS_COUNT, &count.to_le_bytes())?;
                }
                if list != 0 {
                    m.call(m.vslot(list, LIST_CLEAR_SLOT)?, &[list])?;
                }
                m.call(m.vslot(icon, 0)?, &[icon, 1])?;
                m.write(idler + MESSAGE_ICONS_DIRTY, &[1])?;
                changed = true;
            }
            node = next_node;
        }
        if m.u8(idler + MESSAGE_ICONS_DIRTY)? != 0 && list != 0 {
            m.call(m.vslot(list, LIST_CLEAR_SLOT)?, &[list])?;
            let mut cur = m.ptr(idler + MESSAGE_ICONS_HEAD)?;
            let mut walked = 0usize;
            while cur != 0 && walked < MAX_MESSAGE_ICONS {
                walked += 1;
                let icon = m.ptr(cur)?;
                cur = m.ptr(cur + 0x10)?;
                if icon == 0 {
                    continue;
                }
                let entry = icon + ICON_ENTRY;
                if super::gui_queue::settings::icon_visible(m, idler, icon)? {
                    m.call(m.vslot(list, LIST_ADD_SLOT)?, &[list, icon, 1])?;
                    m.call(m.vslot(entry, ENTRY_SHOW_SLOT)?, &[entry])?;
                } else {
                    m.call(m.vslot(entry, ENTRY_HIDE_SLOT)?, &[entry])?;
                }
            }
            m.write(idler + MESSAGE_ICONS_DIRTY, &[0])?;
            changed = true;
        }
    }
    if m.base != 0 && m.ptr(idler + IDLER_OUTLINER)? != 0 && m.ptr(idler + IDLER_SCENE)? != 0 {
        UPDATE_OUTLINER_MAX_HEIGHT.call(m, [idler])?;
    }
    Ok(changed)
}

fn sync_hotkey_and_menu(m: &Memory, idler: usize) -> Result<bool> {
    let mut changed = false;
    let banner = m.ptr(idler + IDLER_HOTKEY_BANNER)?;
    let gui_mgr = m.ptr(idler + IDLER_GUI_MANAGER)?;
    if banner != 0 && gui_mgr != 0 && m.u8(banner + GuiWindow::DEAD)? == 0 {
        let assigning = (HOTKEY_ASSIGNING.call(m, [gui_mgr + HOTKEY_ASSIGN_STATE])? as u8) != 0;
        let open = m.u8(banner + GuiWindow::OPEN)? != 0;
        if assigning != open {
            let gui = banner + GuiWindow::GUI;
            if assigning {
                m.call(m.vslot(gui, window_gui::SHOW)?, &[gui])?;
                let raise = m.vslot(gui, WINDOW_GUI_RAISE_SLOT)?;
                if raise != 0 {
                    m.call(raise, &[gui])?;
                }
            } else {
                m.call(m.vslot(gui, window_gui::HIDE)?, &[gui])?;
            }
            changed = true;
        }
    }
    let picker_win = m.ptr(idler + IDLER_SHORTCUT_PICKER_WIN)?;
    if picker_win != 0 && m.u8(picker_win + GuiWindow::DEAD)? == 0 && m.u8(picker_win + GuiWindow::OPEN)? != 0 {
        let picker = idler + IDLER_SHORTCUT_PICKER;
        if m.ptr(picker)? != 0 {
            let step = m.vslot(picker, SHORTCUT_PICKER_STEP_SLOT)?;
            if step != 0 {
                m.call(step, &[picker])?;
            }
        }
    }
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    if menu != 0 && m.u8(menu + GuiWindow::DEAD)? == 0 && m.u8(menu + GuiWindow::OPEN)? != 0 {
        if let Some(panel) = find_subwindow(m, menu, b"menu_panel")? {
            let save_btn = FIND_BUTTON.call(m, [panel.addr(), c"menu_save_button".as_ptr() as usize])?;
            if save_btn != 0 && m.i32(save_btn + GuiButton::STATE)? == GuiButton::STATE_DISABLED {
                let enable = m.vslot(save_btn, GuiElement::ENABLE_INPUT)?;
                if enable != 0 {
                    m.call(enable, &[save_btn])?;
                    changed = true;
                }
            }
            let stats_btn = FIND_BUTTON.call(m, [panel.addr(), c"menu_stats_button".as_ptr() as usize])?;
            if stats_btn != 0 {
                let stats_enabled = panels::with_interface_session(
                    |p| {
                        let viewer = p.root().viewer;
                        let has_land_or_observer =
                            viewer.acting_country().is_none() || p.countries().by_index(viewer.seen_as().index()).is_some_and(|c| c.owned_provinces > 0);
                        has_land_or_observer && !p.player().observer_runs_time
                    },
                    || true,
                )
                .unwrap_or(true);
                let disabled = m.i32(stats_btn + GuiButton::STATE)? == GuiButton::STATE_DISABLED;
                if stats_enabled && disabled {
                    let enable = m.vslot(stats_btn, GuiElement::ENABLE_INPUT)?;
                    if enable != 0 {
                        m.call(enable, &[stats_btn])?;
                        changed = true;
                    }
                } else if !stats_enabled && !disabled {
                    let disable = m.vslot(stats_btn, GuiElement::DISABLE_INPUT)?;
                    if disable != 0 {
                        m.call(disable, &[stats_btn])?;
                        changed = true;
                    }
                }
            }
        }
    }
    Ok(changed)
}

pub(super) fn step_on_main(m: &Memory, idler: usize) -> Result<bool> {
    if idler == 0 {
        return Ok(false);
    }
    let mut changed = sync_minimap(m, idler)?;
    changed |= sync_breathing_glows(m, idler)?;
    changed |= sync_message_icons(m, idler)?;
    if m.base != 0 {
        let log = m.ptr(idler + IDLER_MESSAGE_LOG)?;
        if log != 0 {
            TRIM_MESSAGE_LOG.call(m, [log])?;
            POLL_MESSAGE_LOG_FILTERS.call(m, [log])?;
        }
        if m.ptr(idler + HUD_ROOT)? != 0 && m.ptr(idler + IDLER_CHAT)? != 0 && m.ptr(idler + IDLER_TIMER)? != 0 {
            AGE_CHAT_LIST.call(m, [idler])?;
        }
    }
    changed |= sync_hotkey_and_menu(m, idler)?;
    Ok(changed)
}

#[derive(Clone, Copy)]
struct CanbuildPulseState {
    general: usize,
    empty: (f32, bool),
    upgrade: (f32, bool),
}

thread_local! {
    static CANBUILD_PULSE: Cell<CanbuildPulseState> = const {
        Cell::new(CanbuildPulseState {
            general: 0,
            empty: (1.0, false),
            upgrade: (1.0, false),
        })
    };
    static BAD_RELIGION_PULSE: Cell<(usize, f32, bool)> = const { Cell::new((0, 1.0, false)) };
    static NO_LEADER_PULSE: Cell<(usize, f32, bool)> = const { Cell::new((0, 1.0, false)) };
}

fn shield_glow_alpha(base_permille: i32, great_power: bool, elapsed: f64, phase_offset: f32) -> f32 {
    let base_amp = (base_permille as f32) / 1000.0_f32;
    let floor = 1.0_f32 - base_amp;
    let (amp, freq) = if great_power { (base_amp * 1.25_f32, 2.0_f32) } else { (base_amp, 1.3_f32) };
    let angle = f64::from(freq) * elapsed + f64::from(phase_offset);
    let wave = (angle.sin() + 1.0) * 0.5;
    (wave as f32) * amp + floor
}

fn step_triangle_alpha(current: f32, rising: bool, dt: f32, rate: f32, floor: f32) -> (f32, bool) {
    let step = if dt.is_finite() && dt > 0.0 { dt.clamp(0.0, 0.1) * rate } else { 0.0_f32 };
    let signed = if rising { step } else { -step };
    let next = current + signed;
    if next >= 1.0_f32 {
        (1.0_f32, false)
    } else if next <= floor {
        (floor, true)
    } else {
        (next, rising)
    }
}

fn wall_clock_seconds(m: &Memory) -> Option<f64> {
    if m.base == 0 {
        return None;
    }
    let clock = m.ptr(m.at(WALL_CLOCK)).ok().filter(|&p| p != 0)?;
    let slot = m.vslot(clock, WALL_CLOCK_SECONDS_SLOT).ok().filter(|&f| f != 0)?;
    let read_sec: unsafe extern "C" fn(usize) -> f64 = unsafe { std::mem::transmute(slot) };
    let sec = unsafe { read_sec(clock) };
    sec.is_finite().then_some(sec)
}

fn set_widget_alpha(m: &Memory, widget: usize, sprite_offset: usize, target_alpha: f32) -> Result<bool> {
    if !target_alpha.is_finite() {
        return Ok(false);
    }
    let sprite_node = m.ptr(widget + sprite_offset)?;
    let current_bits = if sprite_node != 0 { m.u32(sprite_node + IMAGE_ALPHA_OFFSET).ok() } else { None };
    if current_bits == Some(target_alpha.to_bits()) {
        return Ok(false);
    }
    let slot = m.vslot(widget, SET_ALPHA_SLOT)?;
    if slot == 0 {
        return Ok(false);
    }
    let set_alpha: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(slot) };
    unsafe { set_alpha(widget, target_alpha) };
    Ok(true)
}

fn icon_shown(m: &Memory, icon: usize) -> bool {
    GuiElement::from_addr(icon).is_some_and(|e| e.dead(m) == Ok(false) && e.visible(m) == Ok(true) && e.icon_hidden(m) == Ok(false))
}

fn button_shown(m: &Memory, btn: usize) -> bool {
    GuiElement::from_addr(btn).is_some_and(|e| e.dead(m) == Ok(false) && e.visible(m) == Ok(true))
}

fn published_great_power(tag: Tag) -> bool {
    tag.normal() && panels::with_interface_session(|p| p.countries().by_index(tag.index()).is_some_and(|c| c.great_power), || false).unwrap_or(false)
}

fn sync_breathing_glows(m: &Memory, idler: usize) -> Result<bool> {
    let mut changed = false;
    if let Some(now) = wall_clock_seconds(m) {
        let base_permille = m.i32(m.at(SHIELD_GLOW_DEFINE)).unwrap_or(0);
        let top = m.ptr(idler + panels::TOP)?;
        if top != 0 {
            let topbar = m.ptr(top + TOPBAR_WINDOW)?;
            if topbar != 0 && m.u8(topbar + GuiWindow::DEAD)? == 0 && m.u8(topbar + GuiWindow::OPEN)? != 0 {
                let glow = FIND_ICON.call(m, [topbar, c"player_shield_glow".as_ptr() as usize])?;
                if glow != 0 && icon_shown(m, glow) {
                    let start = f64::from_bits(m.u64(top + TOPBAR_GLOW_START)?);
                    let elapsed = if start.is_finite() { now - start } else { now };
                    let viewer = panels::with_interface_session(|p| p.root().viewer.seen_as(), || Tag::NONE).unwrap_or(Tag::NONE);
                    let alpha = shield_glow_alpha(base_permille, published_great_power(viewer), elapsed, 0.0_f32);
                    changed |= set_widget_alpha(m, glow, ICON_SPRITE_NODE, alpha)?;
                }
            }
        }
        let first = m.ptr(idler + panels::FIRST)?;
        let end = m.ptr(idler + IDLER_COUNTRY_PAGES_END)?;
        if first != 0 && end >= first + (DIPLO_TAB_INDEX + 1) * 8 {
            let diplo = m.ptr(first + DIPLO_TAB_INDEX * 8)?;
            if diplo != 0 && m.ptr(diplo)? == m.at(diplomacy_page::CLASS) {
                let win = m.ptr(diplo + diplomacy_page::ROOT)?;
                if win != 0 && m.u8(win + GuiWindow::DEAD)? == 0 && m.u8(win + GuiWindow::OPEN)? != 0 {
                    let glow = FIND_ICON.call(m, [win, c"countryshield_glow".as_ptr() as usize])?;
                    if glow != 0 && icon_shown(m, glow) {
                        let start = f64::from_bits(m.u64(diplo + DIPLO_GLOW_START)?);
                        let elapsed = if start.is_finite() { now - start } else { now };
                        let target = Tag(m.u64(diplo + diplomacy_page::TARGET)?);
                        let alpha = shield_glow_alpha(base_permille, published_great_power(target), elapsed, f32::from_bits(0x3fc9_0fdb));
                        changed |= set_widget_alpha(m, glow, ICON_SPRITE_NODE, alpha)?;
                    }
                }
            }
        }
    }
    let dt = f32::from_bits(m.u32(idler + IDLER_FRAME_INTERVAL)?);
    let prov_mgr = m.ptr(idler + IDLER_PROVINCE_MANAGER)?;
    if prov_mgr != 0 {
        let prov_view = m.ptr(prov_mgr + PROVINCE_MANAGER_VIEW)?;
        if prov_view != 0 {
            let prov_root = m.ptr(prov_view + PROVINCE_VIEW_ROOT)?;
            if prov_root != 0 && m.u8(prov_root + GuiWindow::DEAD)? == 0 && m.u8(prov_root + GuiWindow::OPEN)? != 0 {
                if let Some(prov_win) = find_subwindow(m, prov_root, b"province_window")?.filter(|w| w.open(m).unwrap_or(false)) {
                    let bad_rel = FIND_ICON.call(m, [prov_win.addr(), c"bad_religion_icon".as_ptr() as usize])?;
                    if bad_rel != 0 && icon_shown(m, bad_rel) {
                        let alpha = BAD_RELIGION_PULSE.with(|state| {
                            let (prev_win, cur, rising) = state.get();
                            let (seed_a, seed_r) = if prev_win == prov_win.addr() { (cur, rising) } else { (1.0_f32, false) };
                            let (next_a, next_r) = step_triangle_alpha(seed_a, seed_r, dt, EMPTY_PLOT_ALPHA_RATE, EMPTY_PLOT_ALPHA_FLOOR);
                            state.set((prov_win.addr(), next_a, next_r));
                            next_a
                        });
                        changed |= set_widget_alpha(m, bad_rel, ICON_SPRITE_NODE, alpha)?;
                    }
                }
                if let Some(buildings) = find_subwindow(m, prov_root, b"buildings_window")?.filter(|w| w.open(m).unwrap_or(false)) {
                    if let Some(general) = find_subwindow(m, buildings.addr(), b"general_buildings_window")?.filter(|w| w.open(m).unwrap_or(false)) {
                        let (empty_alpha, upgrade_alpha) = CANBUILD_PULSE.with(|state| {
                            let prev = state.get();
                            let (seed_empty, seed_upgrade) =
                                if prev.general == general.addr() { (prev.empty, prev.upgrade) } else { ((1.0_f32, false), (1.0_f32, false)) };
                            let empty = step_triangle_alpha(seed_empty.0, seed_empty.1, dt, EMPTY_PLOT_ALPHA_RATE, EMPTY_PLOT_ALPHA_FLOOR);
                            let upgrade = step_triangle_alpha(seed_upgrade.0, seed_upgrade.1, dt, UPGRADE_PLOT_ALPHA_RATE, UPGRADE_PLOT_ALPHA_FLOOR);
                            state.set(CanbuildPulseState { general: general.addr(), empty, upgrade });
                            (empty.0, upgrade.0)
                        });
                        let (begin, end) = general.subwindows().bounds(m)?;
                        if begin != 0 && end >= begin && (end - begin).is_multiple_of(SubwindowEntry::SIZE) {
                            let count = ((end - begin) / SubwindowEntry::SIZE).min(MAX_SUBWINDOWS);
                            for i in 0..count {
                                let Some(entry) = SubwindowEntry::from_addr(begin + i * SubwindowEntry::SIZE) else { continue };
                                let Some(plot) = entry.window(m)? else { continue };
                                if plot.dead(m)? {
                                    continue;
                                }
                                let btn = FIND_BUTTON.call(m, [plot.addr(), c"building_canbuild".as_ptr() as usize])?;
                                if btn != 0 && button_shown(m, btn) {
                                    let slot_name = entry.name().read(m)?;
                                    let is_open_slot = slot_name.starts_with(b"empty") || slot_name.starts_with(b"locked");
                                    let alpha = if is_open_slot { empty_alpha } else { upgrade_alpha };
                                    changed |= set_widget_alpha(m, btn, BUTTON_PRIMARY_SPRITE, alpha)?;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let unit_view = m.ptr(idler + IDLER_SELECTION_VIEW)?;
    if unit_view != 0 && m.ptr(unit_view)? == m.at(campaign_classes::UNIT_VIEW) {
        let mut glow_icons = Vec::new();
        let single_owner = m.ptr(unit_view + UNIT_VIEW_SINGLE_PANEL)?;
        if single_owner != 0 {
            let single_root = m.ptr(single_owner + ArmyPanel::WINDOW)?;
            if single_root != 0 && m.u8(single_root + GuiWindow::DEAD)? == 0 && m.u8(single_root + GuiWindow::OPEN)? != 0 {
                if let Some(actual) = find_subwindow(m, single_root, b"actual")?.filter(|w| w.open(m).unwrap_or(false)) {
                    let glow = FIND_ICON.call(m, [actual.addr(), c"no_leader_glow_button".as_ptr() as usize])?;
                    if glow != 0 && icon_shown(m, glow) {
                        glow_icons.push(glow);
                    }
                }
            }
        }
        let bar_root = m.ptr(unit_view + UnitView::SELECTION_BAR)?;
        if bar_root != 0 && m.u8(bar_root + GuiWindow::DEAD)? == 0 && m.u8(bar_root + GuiWindow::OPEN)? != 0 {
            let slot = m.vslot(bar_root, GuiWindow::FIND_LIST_BOX)?;
            if slot != 0 {
                let list = game_string::with_string(m, b"unitlist", |s| m.call(slot, &[bar_root, s]))?;
                if list != 0 {
                    for item in containers::items(m, list + GuiListBox::ROWS, 256)? {
                        let row_win = m.ptr(item + GuiListEntry::ENTRY_WINDOW)?;
                        if row_win != 0 && m.u8(row_win + GuiWindow::DEAD)? == 0 {
                            if let Some(actual) = find_subwindow(m, row_win, b"actual")?.filter(|w| w.open(m).unwrap_or(false)) {
                                let glow = FIND_ICON.call(m, [actual.addr(), c"no_leader_glow_button".as_ptr() as usize])?;
                                if glow != 0 && icon_shown(m, glow) {
                                    glow_icons.push(glow);
                                }
                            }
                        }
                    }
                }
            }
        }
        if !glow_icons.is_empty() {
            let alpha = NO_LEADER_PULSE.with(|state| {
                let (prev_view, cur, rising) = state.get();
                let (seed_a, seed_r) = if prev_view == unit_view { (cur, rising) } else { (1.0_f32, false) };
                let (next_a, next_r) = step_triangle_alpha(seed_a, seed_r, dt, EMPTY_PLOT_ALPHA_RATE, EMPTY_PLOT_ALPHA_FLOOR);
                state.set((unit_view, next_a, next_r));
                next_a
            });
            for glow in glow_icons {
                changed |= set_widget_alpha(m, glow, ICON_SPRITE_NODE, alpha)?;
            }
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::gui::classes,
        test_image::{Image, Object},
    };
    use std::ffi::CStr;

    extern "C" fn find_button(win: usize, key: usize) -> usize {
        let name = unsafe { CStr::from_ptr(key as *const i8) }.to_bytes();
        let m = Memory { base: 0 };
        match name {
            b"custom_mapmode_overlay" => m.ptr(win + 0x10).unwrap_or(0),
            b"ledger_button" => m.ptr(win + 0x18).unwrap_or(0),
            _ => 0,
        }
    }

    extern "C" fn set_button_alpha(btn: usize, alpha: f32) {
        let m = Memory { base: 0 };
        let sprite = m.ptr(btn + BUTTON_PRIMARY_SPRITE).unwrap();
        let _ = m.write(sprite + IMAGE_ALPHA_OFFSET, &alpha.to_bits().to_le_bytes());
    }

    extern "C" fn enable_button(btn: usize) {
        let m = Memory { base: 0 };
        let _ = m.write(btn + GuiButton::STATE, &0i32.to_le_bytes());
    }

    #[test]
    fn minimap_overlay_clears_alpha_at_rest_and_pulses_only_when_editing_open_list() {
        let image = Image::new();
        let m = image.memory();
        image
            .function(FIND_BUTTON.rva(), find_button as *const ())
            .u64(classes::BUTTON + SET_ALPHA_SLOT, set_button_alpha as *const () as u64)
            .u64(classes::BUTTON + GuiElement::ENABLE_INPUT, enable_button as *const () as u64);

        let sprite = Object::new(0x1f0).u32(IMAGE_ALPHA_OFFSET, 1.0f32.to_bits());
        let overlay = Object::new(0x2a0).u64(0, m.at(classes::BUTTON) as u64).u64(BUTTON_PRIMARY_SPRITE, sprite.at() as u64);
        let ledger = Object::new(0x2a0).u64(0, m.at(classes::BUTTON) as u64).i32(GuiButton::STATE, GuiButton::STATE_DISABLED);
        let list_win = Object::new(0x100).u8(GuiWindow::OPEN, 0);
        let sub = Object::new(SubwindowEntry::SIZE)
            .u64(0, c"mapmode_list_window".as_ptr() as u64)
            .u64(game_string::SIZE, 19)
            .u64(game_string::CAPACITY, 31)
            .u64(SubwindowEntry::WINDOW, list_win.at() as u64);
        let root = Object::new(0xa60)
            .u64(0x10, overlay.at() as u64)
            .u64(0x18, ledger.at() as u64)
            .u64(GuiWindow::SUBWINDOWS, sub.at() as u64)
            .u64(GuiWindow::SUBWINDOWS + 8, (sub.at() + SubwindowEntry::SIZE) as u64);
        let minimap = Object::new(0x7c0).u64(MINIMAP_ROOT, root.at() as u64).u8(MINIMAP_FLAGS, 0).u64(MINIMAP_PULSE_PHASE, 1.0f64.to_bits());
        let idler = Object::new(0x1700).u64(InGameIdler::MINIMAP, minimap.at() as u64).u32(IDLER_FRAME_INTERVAL, (1.0f32 / 60.0).to_bits());

        // First frame at rest clears initial alpha 1.0 -> 0.0, zeroes phase, and re-enables ledger_button.
        assert!(sync_minimap(m, idler.at()).unwrap());
        assert_eq!(f32::from_bits(m.u32(sprite.at() + IMAGE_ALPHA_OFFSET).unwrap()), 0.0);
        assert_eq!(m.u64(minimap.at() + MINIMAP_PULSE_PHASE).unwrap(), 0);
        assert_eq!(m.i32(ledger.at() + GuiButton::STATE).unwrap(), 0);

        // Second steady frame at rest makes no further mutation.
        assert!(!sync_minimap(m, idler.at()).unwrap());

        // Editing bit set while `mapmode_list_window` is open pulses alpha via `sin(phase)` and advances phase.
        minimap.set(MINIMAP_FLAGS, &[MINIMAP_EDITING_BIT]);
        minimap.set(MINIMAP_PULSE_PHASE, &1.0f64.to_bits().to_le_bytes());
        list_win.set(GuiWindow::OPEN, &[1]);
        assert!(sync_minimap(m, idler.at()).unwrap());
        let pulsed = f32::from_bits(m.u32(sprite.at() + IMAGE_ALPHA_OFFSET).unwrap());
        assert!((pulsed - 1.0f64.sin() as f32).abs() < 1e-6);
        assert!(f64::from_bits(m.u64(minimap.at() + MINIMAP_PULSE_PHASE).unwrap()) > 1.0);
    }

    #[test]
    fn shield_glow_and_canbuild_alpha_formulas_match_vanilla_bounds_and_reversal() {
        // `0x1435450`: for `base_permille = 800`, `floor = 0.2`, non-GP amplitude = `0.8`, GP amplitude = `1.0`.
        let non_gp_peak = shield_glow_alpha(800, false, std::f64::consts::FRAC_PI_2 / 1.3, 0.0);
        let non_gp_trough = shield_glow_alpha(800, false, -std::f64::consts::FRAC_PI_2 / 1.3, 0.0);
        assert!((non_gp_peak - 1.0).abs() < 1e-5);
        assert!((non_gp_trough - 0.2).abs() < 1e-5);

        let gp_peak = shield_glow_alpha(800, true, 0.0, std::f32::consts::FRAC_PI_2);
        let gp_trough = shield_glow_alpha(800, true, std::f64::consts::PI / 2.0, std::f32::consts::FRAC_PI_2);
        assert!((gp_peak - 1.2).abs() < 1e-5);
        assert!((gp_trough - 0.2).abs() < 1e-5);

        // `0x138a100` (`0.2..=1.0` at `0.75/s`) and `0x138cb00` (`0.55..=1.0` at `0.3/s`).
        for (rate, floor) in [(EMPTY_PLOT_ALPHA_RATE, EMPTY_PLOT_ALPHA_FLOOR), (UPGRADE_PLOT_ALPHA_RATE, UPGRADE_PLOT_ALPHA_FLOOR)] {
            let (mut alpha, mut rising) = (1.0_f32, false);
            for _ in 0..20 {
                (alpha, rising) = step_triangle_alpha(alpha, rising, 0.1, rate, floor);
                assert!((floor..=1.0).contains(&alpha));
            }
            assert!(rising);
            for _ in 0..20 {
                (alpha, rising) = step_triangle_alpha(alpha, rising, 0.1, rate, floor);
                assert!((floor..=1.0).contains(&alpha));
            }
        }
    }

    #[test]
    fn cross_drain_advance_message_icons_tracks_batch_and_date_boundaries() {
        reset_message_icon_sync();
        let image = Image::new();
        let m = image.memory();
        let hud = Object::new(0xa60);
        let idler = Object::new(0x1700).u64(HUD_ROOT, hud.at() as u64);

        assert!(!advance_message_icons_before_dispatch(m, idler.at(), 100 * 24, 1).unwrap());
        assert_eq!(LAST_SYNCED_MESSAGE_BATCH.get(), Some((idler.at(), 100 * 24, 1)));

        // Same batch and date or earlier date does not step backwards.
        assert!(!advance_message_icons_before_dispatch(m, idler.at(), 100 * 24, 1).unwrap());
        assert!(!advance_message_icons_before_dispatch(m, idler.at(), 99 * 24, 2).unwrap());
        assert_eq!(LAST_SYNCED_MESSAGE_BATCH.get(), Some((idler.at(), 100 * 24, 1)));

        // Same date with a new simulation batch flushes dirty icons from batch 1 and records batch 2.
        idler.set(MESSAGE_ICONS_DIRTY, &[1]);
        assert!(!advance_message_icons_before_dispatch(m, idler.at(), 100 * 24, 2).unwrap());
        assert_eq!(LAST_SYNCED_MESSAGE_BATCH.get(), Some((idler.at(), 100 * 24, 2)));

        // Next GUI pass advances from persisted date 100 -> 105.
        assert!(!advance_message_icons_before_dispatch(m, idler.at(), 105 * 24, 3).unwrap());
        assert_eq!(LAST_SYNCED_MESSAGE_BATCH.get(), Some((idler.at(), 105 * 24, 3)));

        reset_message_icon_sync();
        assert_eq!(LAST_SYNCED_MESSAGE_BATCH.get(), None);
    }
}
