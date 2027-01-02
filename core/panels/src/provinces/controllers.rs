//! The province controller belongs to a wrapper on the map manager. Its
//! existing update observer must still see the normal function return.
use super::*;
use crate::publication::Publication;
use eu4_harmony_core_domain::alerts::TradeNodeId;
use eu4_harmony_core_native::{hooked_memory, mid_hook, replace_hook};

const FADE: usize = 0x5c31f0;
const PROVINCE_MANAGER: usize = 0x1220;
const PROVINCE_VIEW: usize = 0x10;
const PROVINCE_ROOT: usize = 0xa0;
const PROVINCE_SELECTION: usize = 0x958;
const COLONY_VIEW: usize = 0x2f0;
const COLONY_ROOT: usize = 0x558;
const COLONY_SELECTION: usize = 0x560;
pub const SIEGE_VIEW: usize = 0x11b8;
pub const OPEN_SIEGE: eu4_harmony_core_native::points::GameFunction<2> = eu4_harmony_core_native::points::GameFunction::at(0x13acae0);
const SIEGE_ROOT: usize = 0x38;
const SIEGE_IDLER: usize = 0x498;
pub const SHOW_SIEGE: usize = 0x368;
const SIEGE_COMBAT: usize = 0x40;
const SIEGE_SELECTION: usize = 0x48;
const TRADE_VIEW: usize = 0x1228;
const TRADE_ROOT: usize = 0xa0;
const NODE_WINDOW: usize = 0xa8;
const COMPANY_WINDOW: usize = 0xb0;
const TRADE_SELECTION: usize = 0xf8;
const TRADE_SLIDE_CLOSE: usize = 0x50e;
const DIPLO_MESSAGE_ICONS: usize = 0x1198;
const SECONDARY_MESSAGE_ICONS: usize = 0x11a0;
const TRADE_OVERLAY: usize = 0x1410;
const OVERLAY_BASE_POS: usize = 0x534;
const WINDOW_SET_POS: usize = 0x30;
const WINDOW_GET_SIZE: usize = 0x158;
use eu4_harmony_core_native::objects::gui::globals::OTHER_CAMERA;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x83186e, "48 8b 87 10 14 00 00 48 8d 54 24 40 48 8b 98 34 05 00 00 48 8b 87 28 12 00 00 48 89 5c 24 30 48 8b 88 a0 00 00 00 48 8b 01 ff 90 58 01 00 00 48 8b 8f 10 14 00 00 48 c1 eb 20 2b 58 04 48 8b 01 89 5c 24 34 48 8b 54 24 30 ff 50 30", "Lift diplomatic message icons above trade node interface").uses(&[TRADE_OVERLAY, OVERLAY_BASE_POS, TRADE_VIEW, TRADE_ROOT, WINDOW_GET_SIZE, WINDOW_SET_POS]),
        Point::keep(0x13cd599, "80 3d af 29 f7 00 00 0f 84 99 00 00 00 48 89 7c 24 38 48 8b bb 80 02 00 00 48 8b 8f 98 11 00 00 48 85 c9 74 0b 48 8b 01 b2 01 ff 90 98 02 00 00 48 8b 8f a0 11 00 00", "Slide message icons aside when opening trade node interface").uses(&[OTHER_CAMERA, DIPLO_MESSAGE_ICONS, GuiWindow::SLIDE_HIDE_ROOT, SECONDARY_MESSAGE_ICONS]),
        Point::keep(0x13cd73e, "80 3d 0a 28 f7 00 00 74 3a 48 8b 9b 80 02 00 00 48 8b 8b 98 11 00 00 48 85 c9 74 09 48 8b 01 ff 90 88 02 00 00 48 8b 8b a0 11 00 00", "Restore message icons when closing trade node interface").uses(&[OTHER_CAMERA, DIPLO_MESSAGE_ICONS, GuiWindow::SLIDE_SHOW_ROOT, SECONDARY_MESSAGE_ICONS]),
        Point::keep(0x13cd6d7,"48 8b 88 10 14 00 00 48 8b 01 48 8b 91 34 05 00 00 ff 50 30 80 bb 0e 05 00 00 00 75 1b 40 84 ff 75 16 48 8b 8b a0 00 00 00 48 83 c1 30 48 8b 01 ff 90 90 00 00 00 eb 12 48 8b 8b a0 00 00 00 b2 01 48 8b 01 ff 90 90 02 00 00","reset trade overlay and close trade panel").uses(&[0x1410,0x534,0x50e]),
        Point::keep(0x818159,"48 8b 01 ff 90 f0 02 00 00 84 c0 75 59 33 ff 83 7b 30 02 74 1c f3 0f 10 0d 8e 94 5a 01 48 8b 4b 28 e8 71 b0 da ff 48 89 7b 28 c7 43 30 02 00 00 00","stop siege sound unless the window retains the siege").uses(&[0x2f0,0x30,0x28]),
        Point::keep(FADE,"48 8b 05 59 8d e6 01 4c 8b c1 48 8b 90 48 03 00 00","fade an application sound handle").uses(&[0x348]),
        Point::keep(0x81818a,"48 8b 4b 38 48 8b 01 48 8b 91 34 05 00 00 ff 50 30 48 8b 4b 38 48 83 c1 30 48 8b 01 ff 90 08 01 00 00 48 8b 4b 38 b2 01 48 8b 01 ff 90 98 02 00 00 48 89 7b 40","clear siege target").uses(&[0x298,0x40,0x108,0x534]),
        Point::keep(0x8317b9,"48 8b 87 a0 5b 00 00 48 89 5c 24 38 48 8b 58 28 48 85 db 74 4b 48 8b 8b c8 01 00 00 48 85 c9 74 3f 8b 81 88 02 00 00 ff c8 83 f8 02 77 32","fleet trade mission picker").uses(&[0x5ba0,0x28,0x1c8,0x288]),
        Point::keep(0x81d465, "49 8b 8e 20 12 00 00 e8 7f e9 b7 00", "province manager").uses(&[PROVINCE_MANAGER]),
        Point::keep(0x139be29, "48 89 47 10", "province view in manager").uses(&[PROVINCE_VIEW]),
        Point::keep(0x13470e8, "48 8b 89 a0 00 00 00", "province root").uses(&[PROVINCE_ROOT]),
        Point::keep(0x13469ff, "48 8b 8e f0 02 00 00 48 8b 81 58 05 00 00", "colonisation panel and window").uses(&[COLONY_VIEW, COLONY_ROOT]),
        Point::keep(0xe321bf, "48 8b 8e 60 05 00 00", "colonisation selection").uses(&[COLONY_SELECTION]),
        Point::keep(0x814dc9, "49 8b 8d b8 11 00 00 48 85 c9", "siege view").uses(&[SIEGE_VIEW]),
        Point::keep(0x13acac0, "48 8b 41 38", "siege root").uses(&[SIEGE_ROOT]),
        Point::replace_hook(OPEN_SIEGE, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "select combat without following its location", &SELECT_SIEGE),
        Point::keep(0x13acafa, "48 8b 81 98 04 00 00 80 b8 68 03 00 00 00", "map permits siege window").uses(&[SIEGE_IDLER, SHOW_SIEGE]),
        Point::keep(0x13af1ef, "c6 80 68 03 00 00 00", "Open the province instead of its siege").uses(&[SHOW_SIEGE]),
        Point::keep(0x13af40c, "c6 80 68 03 00 00 00", "Select besiegers without reopening the siege").uses(&[SHOW_SIEGE]),
        Point::keep(0x139c1a5, "c6 82 68 03 00 00 01", "Reopen the siege from the province").uses(&[SHOW_SIEGE]),
        Point::keep(0x13acb0e, "48 89 51 40", "selected combat").uses(&[SIEGE_COMBAT]),
        Point::keep(0x13ad9ff, "48 8b 51 48", "siege location").uses(&[SIEGE_SELECTION]),
        Point::keep(0x814f82, "49 8b 8d 28 12 00 00 48 8b 81 a0 00 00 00", "trade view and window").uses(&[TRADE_VIEW, TRADE_ROOT]),
        Point::keep(0x13d1e02, "48 8b 81 f8 00 00 00", "trade selection").uses(&[TRADE_SELECTION]),
        Point::mid_hook(0x1347a80, "48 85 d2 0f 84 4b 01 00 00", "route province selection before inspecting geography", &SELECT),
        Point::keep(0x1347a89, "48 39 91 58 09 00 00", "compare selected province").uses(&[PROVINCE_SELECTION]),
        Point::keep(0x1347bd4, "48 3b b7 58 09 00 00", "clear selected province").uses(&[PROVINCE_SELECTION]),
        Point::keep(0x1348343, "4c 8d 5c 24 70 49 8b 5b 38 49 8b 73 40 49 8b 7b 48 49 8b e3 41 5f 41 5e 41 5d 41 5c 5d c3", "selection return"),
        Point::keep(0x1347bf9, "48 89 b7 58 09 00 00", "store province selection").uses(&[PROVINCE_SELECTION]),
        Point::mid_hook(0x13468f8, "48 83 b9 58 09 00 00 00", "province selection before world reads", &UPDATE).uses(&[PROVINCE_SELECTION]),
        Point::keep(0x1346906, "e8 85 ce 00 00", "province update with a selection"),
        Point::keep(0x1346f7b, "4c 8d 9c 24 a0 00 00 00 49 8b 5b 20 49 8b 73 28 49 8b 7b 30 4d 8b 63 38 49 8b e3 41 5f 41 5e 5d c3", "province update return"),
        Point::replace_hook(0x13d12e0, "48 8b c4 48 89 58 10 48 89 68 18 48 89 70 20", "trade node selection", &SELECT_TRADE),
        Point::keep(0x13d132b, "48 8b 81 b0 00 00 00", "trade company window").uses(&[COMPANY_WINDOW]),
        Point::keep(0x13d1334, "48 8b 81 a8 00 00 00 48 89 81 a0 00 00 00", "trade node window").uses(&[NODE_WINDOW, TRADE_ROOT]),
        Point::replace_hook(0x13d52f0, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 56", "trade links refresh", &TRADE_LINKS),
        Point::replace_hook(0x13d74d0, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 48 8b fa", "trade sort", &TRADE_SORT),
        Point::replace_hook(0x13d7020, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 41 54", "Trade company assignment click", &TRADE_COMPANY_CLICK),
        // The deferred envoy call owns the entry address. Its first
        // instruction only saves rbx in the caller's home space.
        Point::replace_hook(0x13d6125, "48 89 74 24 18 48 89 7c 24 20 55 41 56 41 57", "trade envoy rows", &TRADE_ENVOYS),
        Point::mid_hook_after_call(0x13cd647, "48 8b 8b a0 00 00 00", "trade opening before node name and charts", &OPEN_TRADE).uses(&[TRADE_ROOT]),
        Point::keep(0x13cd64e, "48 8d 15 f3 a3 8e 00", "trade opening looks up cancel"),
        Point::keep(0x13cd6b3, "c6 83 0e 05 00 00 00 48 83 c4 20 5b c3", "trade opening return").uses(&[TRADE_SLIDE_CLOSE]),
        Point::replace_hook(0x13d46a0, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 98 f0 ff ff", "trade country rows", &TRADE_COUNTRIES),
        Point::replace_hook(0x134df00, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20", "state selection refresh", &STATE_SELECTION),
        Point::replace_hook(0x1376420, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "province status refresh", &PROVINCE_STATUS),
        Point::replace_hook(0x134ad00, "40 53 48 83 ec 20 48 8b 91 58 09 00 00 48 8b d9", "Guard the native history toggle while selection is pending", &PROVINCE_HISTORY),
        Point::keep(0x134d657, "e8 74 6a ae ff", "province delegates to colony hover"),
        Point::keep(0xb7d3a9, "e8 32 36 83 00", "siege hover dispatch"),
        Point::keep(0xb86a42, "e8 49 b3 84 00", "trade hover dispatch"),
        Point::replace_hook(0x1373fd0, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 c8", "province refresh", &PROVINCE),
        Point::replace_hook(0x1390880, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 d8", "building refresh", &BUILDINGS),
        Point::replace_hook(0x13470c0, "48 89 5c 24 20 55 56 57 41 54 41 55 41 56 41 57", "province header", &HEADER),
        Point::replace_hook(0x1350e10, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 a8", "state refresh", &STATE),
        Point::replace_hook(0xe31a50, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 c8", "colonisation refresh", &COLONY),
        Point::replace_hook(0x13ad9c0, "48 8b c4 55 53 56 57 41 54 41 55 41 56 41 57", "siege refresh", &SIEGE),
        Point::replace_hook(0x13d77e0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "trade charts", &TRADE_CHARTS),
        Point::replace_hook(0x13cfb60, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 78 ff ff ff", "trade refresh", &TRADE),
        Point::replace_hook(0x134b230, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "province and state hover", &PROVINCE_HOVER),
        Point::replace_hook(0xe340d0, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41 55 41 56 41 57", "colonisation hover", &COLONY_HOVER),
        Point::replace_hook(0x13b09e0, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "siege hover", &SIEGE_HOVER),
        Point::replace_hook(0x13d1d90, "4c 89 44 24 18 48 89 54 24 10 55 53 56 57 41 54", "trade hover", &TRADE_HOVER),
    ]
}
fn native(game_path: bool, ordered: bool) -> bool {
    game_path || !ordered
}
pub(super) fn bypass() -> bool {
    native(crate::host().game_path(), panels::uses_ordered_inputs())
}

thread_local! {
    static OPENING:std::cell::Cell<Option<Query>>=const{std::cell::Cell::new(None)};
}
pub(super) fn cancel_open() {
    OPENING.set(None);
}
pub(super) fn has_opening() -> bool {
    OPENING.get().is_some()
}
fn slide_trade_message_icons(w: &WidgetPass, idler: usize, opening: bool) -> Result<()> {
    if idler == 0 || w.m.base == 0 || w.m.u8(w.m.at(OTHER_CAMERA))? == 0 {
        return Ok(());
    }
    let icons = w.m.ptr(idler + DIPLO_MESSAGE_ICONS)?;
    let second = w.m.ptr(idler + SECONDARY_MESSAGE_ICONS)?;
    if opening {
        w.set(icons, GuiWindow::SLIDE_HIDE_ROOT, &[icons, 1])?;
        if second != 0 && w.m.u8(second + GuiWindow::OPEN)? != 0 {
            w.set(second, GuiWindow::SLIDE_HIDE_ROOT, &[second, 1])?;
        }
    } else {
        w.set(icons, GuiWindow::SLIDE_SHOW_ROOT, &[icons])?;
        if second != 0 && w.m.u8(second + GuiWindow::OPEN)? == 0 {
            w.set(second, GuiWindow::SLIDE_SHOW_ROOT, &[second])?;
        }
    }
    Ok(())
}

pub(super) fn reveal(w: &WidgetPass, live: Live) -> Result<()> {
    if OPENING.get() == Some(live.query) {
        let root = live.root.addr();
        match live.query.view {
            View::Province => w.slide_show_root(root)?,
            View::Colony => w.slide_show(root)?,
            View::Trade => {
                let idler = panels::gui_idler_addr();
                w.slide_show(root)?;
                slide_trade_message_icons(w, idler, true)?;
                if idler != 0 {
                    lift_overlay(w, w.m.ptr(idler + TRADE_OVERLAY)?, root)?;
                }
            }
            View::Siege => {
                w.slide_show(root)?;
                w.call(root, GuiWindow::RAISE_NODE, &[root])?;
            }
        }
        cancel_open();
    }
    Ok(())
}
fn fleet_picker_active(m: &Memory, idler: usize) -> Result<bool> {
    let units = m.ptr(idler + 0x5ba0)?;
    if units == 0 {
        return Ok(false);
    }
    let view = m.ptr(units + 0x28)?;
    if view == 0 {
        return Ok(false);
    }
    let fleet = m.ptr(view + 0x1c8)?;
    Ok(fleet != 0 && matches!(m.u32(fleet + 0x288)?, 1..=3))
}

pub fn open_trade_node_on_gui(m: &Memory, idler: usize, publication: &Publication, id: TradeNodeId) -> Result<()> {
    open_trade_node_at(m, idler, publication, id, None)
}

pub(super) fn open_trade_node_at(m: &Memory, idler: usize, publication: &Publication, id: TradeNodeId, center: Option<ProvinceId>) -> Result<()> {
    let Some(node) = publication.trade_node_controller_slot(id) else { return Ok(()) };
    if idler == 0 || fleet_picker_active(m, idler)? {
        return Ok(());
    }
    panels::close_conflicting_panels_keeping(m, idler, Some(panels::KeptMapPanel::Trade))?;
    let owner = m.ptr(idler + TRADE_VIEW)?;
    if owner == 0 || node == 0 {
        return Ok(());
    }
    choose_trade(m, owner, node)?;
    m.write(owner + TRADE_SLIDE_CLOSE, &[0])?;
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let trade_root = m.ptr(owner + TRADE_ROOT)?;
    if !w.is_sliding_open(trade_root)? {
        OPENING.set(Query::selected(View::Trade, node));
    } else if OPENING.get().is_some_and(|q| q.view == View::Trade) {
        cancel_open();
    }
    if let Some(location) = center {
        crate::host().center(m, idler, location)?;
    }
    Ok(())
}

pub fn select_province_on_gui(m: &Memory, idler: usize, publication: &Publication, id: ProvinceId) -> Result<()> {
    let Some(reference) = publication.provinces().province_controller_slot(id) else { return Ok(()) };
    panels::close_conflicting_panels_keeping(m, idler, Some(panels::KeptMapPanel::Province))?;
    crate::host().select_map_province(publication.root(), id);
    let manager = m.ptr(idler + PROVINCE_MANAGER)?;
    if manager != 0 {
        let owner = m.ptr(manager + PROVINCE_VIEW)?;
        if owner != 0 {
            select_province(m, owner, reference, true)?;
        }
    }
    Ok(())
}

fn close_views(m: &Memory, idler: usize, views: &[View]) -> Result<bool> {
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let mut closed = false;
    for &view in views {
        if let Some(panel) = controller(m, idler, view)? {
            dismiss_controller(&w, idler, panel)?;
            closed = true;
        }
    }
    if closed {
        panels::pass::invalidate_projection();
        crate::host().bump_gui_reuse_epoch();
    }
    Ok(closed)
}

pub fn close_province_panels(m: &Memory, idler: usize) -> Result<bool> {
    close_views(m, idler, &[View::Province, View::Colony])
}

pub fn close_siege(m: &Memory, idler: usize) -> Result<()> {
    close_views(m, idler, &[View::Siege]).map(drop)
}

pub fn close_trade(m: &Memory, idler: usize) -> Result<()> {
    close_views(m, idler, &[View::Trade]).map(drop)
}
pub fn close_map_panels(m: &Memory, idler: usize) -> Result<bool> {
    close_views(m, idler, &[View::Trade, View::Siege])
}

pub fn close_all_on_gui(m: &Memory, idler: usize) -> Result<()> {
    close_province_panels(m, idler)?;
    close_map_panels(m, idler).map(drop)
}

fn lift_overlay(w: &WidgetPass, overlay: usize, trade_root: usize) -> Result<()> {
    if overlay == 0 || trade_root == 0 {
        return Ok(());
    }
    let base = w.m.u64(overlay + OVERLAY_BASE_POS)?;
    let mut scratch = [0i32; 2];
    let out = w.call(trade_root, WINDOW_GET_SIZE, &[trade_root, scratch.as_mut_ptr() as usize])?;
    let height = if out != 0 { w.m.i32(out + 4)? } else { scratch[1] };
    let base_x = base as i32;
    let lifted_y = ((base >> 32) as i32).wrapping_sub(height);
    let packed = (base_x as u32 as usize) | ((lifted_y as u32 as usize) << 32);
    w.set(overlay, WINDOW_SET_POS, &[overlay, packed])
}

fn reset_overlay(w: &WidgetPass, root: usize) -> Result<()> {
    if root != 0 {
        w.set(root, WINDOW_SET_POS, &[root, w.m.ptr(root + OVERLAY_BASE_POS)?])?;
    }
    Ok(())
}

pub(super) fn dismiss(w: &WidgetPass, idler: usize, live: Live) -> Result<()> {
    dismiss_controller(w, idler, live.into())
}

fn dismiss_controller(w: &WidgetPass, idler: usize, panel: Controller) -> Result<()> {
    let m = w.m;
    match panel.view {
        View::Province => {
            super::retire_edicts_on_gui(m);
            panels::dialogs::rename::flush_places(m)?;
        }
        View::Colony => {}
        View::Trade => {
            m.write(panel.owner + project::PICKING_MERCHANT, &[0])?;
            slide_trade_message_icons(w, idler, false)?;
            reset_overlay(w, m.ptr(idler + TRADE_OVERLAY)?)?;
            panels::defer_native_pause_removal(HostWindowId::from_addr(panel.owner));
        }
        View::Siege => {
            if m.u32(panel.owner + 0x30)? != 2 {
                let sound = m.u64(panel.owner + 0x28)?;
                // SAFETY: 0x81816e passes the sound in RCX and duration in XMM1.
                unsafe {
                    let fade: unsafe extern "C" fn(u64, f32) = std::mem::transmute(m.at(FADE));
                    fade(sound, 1.0);
                }
                m.write(panel.owner + 0x28, &0u64.to_le_bytes())?;
                m.write(panel.owner + 0x30, &2u32.to_le_bytes())?;
            }
            reset_overlay(w, panel.root.addr())?;
            let gui = panel.root.addr() + GuiWindow::GUI;
            w.set(gui, 0x108, &[gui])?;
        }
    }
    if OPENING.get().is_some_and(|q| q.view == panel.view) {
        cancel_open();
    }
    close(w, panel)
}

fn close(w: &WidgetPass, panel: Controller) -> Result<()> {
    let root = panel.root.addr();
    if root == 0 {
        return Ok(());
    }
    match panel.view {
        View::Province => w.set(root, GuiWindow::SLIDE_HIDE_ROOT, &[root, 1]),
        View::Colony => w.set(root, GuiWindow::SLIDE_HIDE, &[root, 1]),
        View::Siege => {
            w.m.write(panel.owner + SIEGE_COMBAT, &0usize.to_ne_bytes())?;
            w.set(root, GuiWindow::SLIDE_HIDE_ROOT, &[root, 1])
        }
        View::Trade => {
            if w.m.u8(panel.owner + TRADE_SLIDE_CLOSE)? != 0 {
                w.set(root, GuiWindow::SLIDE_HIDE, &[root, 1])
            } else {
                w.window(root, false)
            }
        }
    }
}
pub(super) fn redirect(w: &WidgetPass, live: Live, destination: View) -> Result<()> {
    if live.query.view == View::Trade && destination != View::Trade {
        let idler = panels::gui_idler_addr();
        slide_trade_message_icons(w, idler, false)?;
        if idler != 0 {
            reset_overlay(w, w.m.ptr(idler + TRADE_OVERLAY)?)?;
        }
    }
    if live.query.view == View::Province {
        panels::dialogs::rename::flush_places(w.m)?;
    }
    close(w, live.into())?;
    OPENING.set(Some(live.query.with_view(destination)));
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(())
}
pub(super) fn select_from_page(m: &Memory, owner: usize, context: PublicationRoot, id: ProvinceId) -> Result<()> {
    let slot =
        panels::with_interface_session(|p| p.root().same_context(&context).then(|| p.provinces().province_controller_slot(id)).flatten(), || None).flatten();
    if let Some(reference) = slot {
        select_province(m, owner, reference, true)?;
    }
    Ok(())
}

fn select_province(m: &Memory, owner: usize, reference: usize, show: bool) -> Result<()> {
    if !panels::on_gui_thread() {
        return Ok(());
    }
    if show && reference != 0 {
        let idler = panels::gui_idler_addr();
        if idler != 0 {
            let _ = crate::host().clear_province_highlights(m, idler, true);
        }
    }
    let changed = m.ptr(owner + PROVINCE_SELECTION)? != reference;
    let colony = m.ptr(owner + COLONY_VIEW)?;
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let province_root = m.ptr(owner + PROVINCE_ROOT)?;
    let colony_root = if colony != 0 { m.ptr(colony + COLONY_ROOT)? } else { 0 };
    if reference == 0 || !show {
        super::retire_edicts_on_gui(m);
        panels::dialogs::rename::flush_places(m)?;
        cancel_open();
        w.slide_hide_root(province_root)?;
        w.slide_hide(colony_root)?;
    } else if changed {
        let province_was_open = w.is_sliding_open(province_root)?;
        let colony_was_open = w.is_sliding_open(colony_root)?;
        super::retire_edicts_on_gui(m);
        panels::dialogs::rename::flush_places(m)?;
        cancel_open();
        if province_was_open {
            super::freeze_view_bindings(View::Province);
        } else {
            w.hide_root(province_root)?;
        }
        if colony_was_open {
            super::freeze_view_bindings(View::Colony);
        } else {
            w.slide_hide(colony_root)?;
        }
    }
    // The reference is copied only between the GUI controllers. No world
    // object is read while deciding whether to request a new page.
    m.write(owner + PROVINCE_SELECTION, &reference.to_ne_bytes())?;
    if colony != 0 {
        m.write(colony + COLONY_SELECTION, &reference.to_ne_bytes())?;
    }
    if show && reference != 0 && OPENING.get().is_none() && !w.is_sliding_open(province_root)? && !w.is_sliding_open(colony_root)? {
        OPENING.set(Query::selected(View::Province, reference));
    }
    if changed || OPENING.get().is_some() {
        panels::pass::invalidate_projection();
        crate::host().bump_gui_reuse_epoch();
    }
    Ok(())
}
fn select(owner: usize, reference: usize, show: bool) -> Result<()> {
    if !panels::on_gui_thread() {
        return Ok(());
    }
    let m = hooked_memory();
    select_province(&m, owner, reference, show)
}
fn choose_siege(owner: usize, combat: usize) -> Result<()> {
    if !panels::on_gui_thread() {
        return Ok(());
    }
    let m = hooked_memory();
    let idler = m.ptr(owner + SIEGE_IDLER)?;
    if idler == 0 || m.u8(idler + SHOW_SIEGE)? == 0 {
        return Ok(());
    }
    if m.ptr(owner + SIEGE_COMBAT)? != combat {
        m.write(owner + SIEGE_SELECTION, &0usize.to_ne_bytes())?;
    }
    m.write(owner + SIEGE_COMBAT, &combat.to_ne_bytes())?;
    let root = m.ptr(owner + SIEGE_ROOT)?;
    let w = WidgetPass::new(&m, &panels::uses_ordered_inputs);
    if combat == 0 {
        if OPENING.get().is_some_and(|q| q.view == View::Siege) {
            cancel_open();
        }
        w.slide_hide_root(root)?;
    } else if !w.is_sliding_open(root)? {
        OPENING.set(Query::selected(View::Siege, combat));
    }
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(())
}
replace_hook! {
    SELECT_SIEGE(ctx)=>{
        if bypass(){return Replace::Original}
        if let Err(e)=choose_siege(ctx.rcx,ctx.rdx){
            log_once!("drawing: siege selection failed: {e}");
        }
        Replace::Return
    }
}
fn choose_trade(m: &Memory, owner: usize, node: usize) -> Result<()> {
    if !panels::on_gui_thread() {
        return Ok(());
    }
    if m.ptr(owner + TRADE_SELECTION)? != node {
        super::freeze_view_bindings(View::Trade);
    }
    m.write(owner + TRADE_SELECTION, &node.to_ne_bytes())?;
    m.write(owner + project::PICKING_MERCHANT, &[0])?;
    if m.ptr(owner + TRADE_ROOT)? == 0 {
        let root = m.ptr(owner + NODE_WINDOW)?;
        m.write(owner + TRADE_ROOT, &root.to_ne_bytes())?;
    }
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(())
}
replace_hook! {
    SELECT_TRADE(ctx)=>{
        if bypass(){return Replace::Original}
        if let Err(e)=choose_trade(&hooked_memory(),ctx.rcx,ctx.rdx){
            log_once!("drawing: node selection failed: {e}");
        }
        Replace::Return
    }
}
mid_hook! {
    OPEN_TRADE(ctx)->Game=0x13cd64e,Done=0x13cd6b3=>{
        if bypass(){
            ctx.rcx=hooked_memory().ptr(ctx.rbx+TRADE_ROOT).unwrap_or_default();
            return Exit::Game;
        }
        Exit::Done
    }
}

pub(super) fn route_trade(m: &Memory, live: Live, company: bool, valid: &dyn Fn() -> bool) -> Result<bool> {
    let root = m.ptr(live.owner + if company { COMPANY_WINDOW } else { NODE_WINDOW })?;
    if root == 0 || root == live.root.addr() || m.u8(root + GuiWindow::DEAD)? != 0 {
        return Ok(false);
    }
    let pass = WidgetPass::new(m, valid);
    pass.window(live.root.addr(), false)?;
    pass.check()?;
    m.write(live.owner + TRADE_ROOT, &root.to_ne_bytes())?;
    pass.slide_show(root)?;
    let idler = panels::gui_idler_addr();
    if idler != 0 {
        lift_overlay(&pass, m.ptr(idler + TRADE_OVERLAY)?, root)?;
    }
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(true)
}
mid_hook! {
    SELECT(ctx) -> Compare=0x1347a89, Clear=0x1347bd4, Done=0x1348343 => {
        if bypass(){ return if ctx.rdx==0 {Exit::Clear}else{Exit::Compare}; }
        if let Err(e)=select(ctx.rdi,ctx.rsi,ctx.r12 as u8!=0){
            log_once!("drawing: province selection failed: {e}");
        }
        Exit::Done
    }
}
mid_hook! {
    UPDATE(ctx) -> Selected = 0x1346906, Done = 0x1346f7b => {
        if bypass(){
            return if hooked_memory().ptr(ctx.rcx+PROVINCE_SELECTION).unwrap_or_default()!=0{Exit::Selected}else{Exit::Done};
        }
        Exit::Done
    }
}
macro_rules! refresh {
    ($name:ident,$value:expr) => {
        replace_hook! {$name(ctx)=>{
            if bypass(){return Replace::Original}
            ctx.rax=$value;
            Replace::Return
        }}
    };
}
refresh!(PROVINCE, 0);
refresh!(PROVINCE_STATUS, 0);
refresh!(PROVINCE_HISTORY, 0);
refresh!(STATE_SELECTION, 0);
refresh!(TRADE_COUNTRIES, 0);
refresh!(TRADE_SORT, 0);
// The controller retains this native listener while the window switches
// nodes. Never let an unbound click rebuild a province list on the GUI.
refresh!(TRADE_COMPANY_CLICK, 0);
refresh!(TRADE_LINKS, 0);
refresh!(TRADE_ENVOYS, 0);
refresh!(HEADER, 0);
refresh!(STATE, 0);
refresh!(BUILDINGS, 0);
refresh!(COLONY, 1);
refresh!(TRADE, 0);
refresh!(TRADE_CHARTS, 0);
// The map manager interprets false as an instruction to close the siege.
// Only a resolved answer can decide that the siege ended.
refresh!(SIEGE, 1);
macro_rules! provider {
    ($name:ident,$view:expr) => {
        replace_hook! {$name(ctx)=>{
            if bypass(){return Replace::Original}
            ctx.rax=hover($view,ctx.rcx,ctx.rdx,ctx.r8);
            Replace::Return
        }}
    };
}
provider!(PROVINCE_HOVER, View::Province);
provider!(COLONY_HOVER, View::Colony);
provider!(SIEGE_HOVER, View::Siege);
provider!(TRADE_HOVER, View::Trade);

// Closing a controller must also work while its selection is empty.
#[derive(Clone, Copy)]
struct Controller {
    view: View,
    owner: usize,
    root: HostWindowId,
}

impl From<Live> for Controller {
    fn from(live: Live) -> Self {
        Self { view: live.query.view, owner: live.owner, root: live.root }
    }
}

// A closed province window may still own our attached plots. Check its
// current controller without following any pointer kept by the old host.
pub(super) fn owns_province(m: &Memory, idler: usize, live: Live) -> bool {
    use eu4_harmony_core_native::objects::campaign::classes;
    if live.query.view != View::Province || idler == 0 || m.ptr(idler) != Ok(m.at(classes::MAP_MANAGER)) {
        return false;
    }
    let Ok(manager) = m.ptr(idler + PROVINCE_MANAGER) else { return false };
    manager != 0
        && m.ptr(manager + PROVINCE_VIEW) == Ok(live.owner)
        && m.ptr(live.owner + PROVINCE_ROOT) == Ok(live.root.addr())
        && m.u8(live.root.addr() + GuiWindow::DEAD) == Ok(0)
}

fn controller(m: &Memory, idler: usize, view: View) -> Result<Option<Controller>> {
    if idler == 0 {
        return Ok(None);
    }
    let (owner, root) = match view {
        View::Province | View::Colony => {
            let manager = m.ptr(idler + PROVINCE_MANAGER)?;
            if manager == 0 {
                return Ok(None);
            }
            let parent = m.ptr(manager + PROVINCE_VIEW)?;
            if parent == 0 {
                return Ok(None);
            }
            if view == View::Province {
                (parent, PROVINCE_ROOT)
            } else {
                (m.ptr(parent + COLONY_VIEW)?, COLONY_ROOT)
            }
        }
        View::Siege => (m.ptr(idler + SIEGE_VIEW)?, SIEGE_ROOT),
        View::Trade => (m.ptr(idler + TRADE_VIEW)?, TRADE_ROOT),
    };
    if owner == 0 {
        return Ok(None);
    }
    let root = m.ptr(owner + root)?;
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 {
        return Ok(None);
    }
    let native_open = m.u8(root + GuiWindow::OPEN)? != 0 && m.i32(root + GuiWindow::SLIDE_STATE)? != GuiWindow::SLIDE_CLOSING;
    if OPENING.get().is_none_or(|query| query.view != view) && !panels::displayed_open(root, native_open) {
        return Ok(None);
    }
    Ok(Some(Controller { view, owner, root: HostWindowId::from_addr(root) }))
}

#[cfg(feature = "dev")]
pub(crate) fn inspection_roots(m: &Memory, idler: usize) -> Result<Vec<HostWindowId>> {
    let mut roots = Vec::new();
    for view in [View::Province, View::Colony, View::Trade, View::Siege] {
        if let Some(c) = controller(m, idler, view)? {
            roots.push(c.root);
            if view == View::Province {
                let edicts =
                    super::HOSTS.with_borrow(|hosts| hosts.get(&View::Province).and_then(|h| h.display.edicts_window.as_ref().map(|e| e.window.addr())));
                if let Some(win) = edicts {
                    if win != 0 && m.u8(win + GuiWindow::DEAD)? == 0 && m.u8(win + GuiWindow::OPEN)? != 0 {
                        roots.push(HostWindowId::from_addr(win));
                    }
                }
            }
        }
    }
    Ok(roots)
}

pub(super) fn live(m: &Memory, idler: usize, view: View) -> Result<Option<Live>> {
    let Some(Controller { owner, root, .. }) = controller(m, idler, view)? else { return Ok(None) };
    let selection = match view {
        View::Province => PROVINCE_SELECTION,
        View::Colony => COLONY_SELECTION,
        View::Trade => TRADE_SELECTION,
        View::Siege => SIEGE_COMBAT,
    };
    // Read the controller field once. Never follow the selected reference.
    let reference = m.ptr(owner + selection)?;
    let Some(query) = Query::selected(view, reference) else { return Ok(None) };
    if OPENING.get().is_some_and(|pending| pending.view == view && pending != query) {
        return Ok(None);
    }
    Ok(Some(Live { owner, root, query }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trade_slides_secondary_icons_only_when_their_open_state_changes() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        const SLIDE: usize = 8;
        extern "C" fn hide(window: usize, animate: usize) {
            unsafe { *((window + SLIDE) as *mut u8) = animate as u8 };
        }
        extern "C" fn show(window: usize) {
            unsafe { *((window + SLIDE) as *mut u8) = 2 };
        }
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
        let image = Image::new();
        let w = WidgetPass::new(image.memory(), &|| true);
        let methods = Object::new(GuiWindow::SLIDE_HIDE_ROOT + 8)
            .u64(GuiWindow::SLIDE_HIDE_ROOT, hide as *const () as u64)
            .u64(GuiWindow::SLIDE_SHOW_ROOT, show as *const () as u64);
        let icons = Object::new(0x100).u64(0, methods.at() as u64);
        let second = Object::new(0x100).u64(0, methods.at() as u64);
        let idler = Object::new(SECONDARY_MESSAGE_ICONS + 8).u64(DIPLO_MESSAGE_ICONS, icons.at() as u64).u64(SECONDARY_MESSAGE_ICONS, second.at() as u64);
        image.i32(OTHER_CAMERA, 0);
        slide_trade_message_icons(&w, idler.at(), true).unwrap();
        assert_eq!(w.m.u8(icons.at() + SLIDE), Ok(0));
        image.i32(OTHER_CAMERA, 1);
        for (opening, open, expected) in [(true, 0, 0), (true, 1, 1), (false, 1, 0), (false, 0, 2)] {
            second.set(GuiWindow::OPEN, &[open]);
            second.set(SLIDE, &[0]);
            slide_trade_message_icons(&w, idler.at(), opening).unwrap();
            assert_eq!(w.m.u8(icons.at() + SLIDE), Ok(if opening { 1 } else { 2 }));
            assert_eq!(w.m.u8(second.at() + SLIDE), Ok(expected));
        }
    }

    #[test]
    fn escape_dismisses_trade_even_when_the_selection_is_empty() {
        use eu4_harmony_core_native::{objects::gui::window_gui, test_image::Object};
        extern "C" fn hide(gui: usize) -> usize {
            let root = gui - GuiWindow::GUI;
            (Memory { base: 0 }).write(root + GuiWindow::OPEN, &[0]).unwrap();
            0
        }
        let _lock = panels::test_publication_lock();
        panels::panel_bus().install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(panels::Tag(1))).unwrap();
        let m = &Memory { base: 0 };
        let table = Object::new(window_gui::HIDE + 8).u64(window_gui::HIDE, hide as *const () as usize as u64);
        let root = Object::new(0xb00).u8(GuiWindow::OPEN, 1).points_to(GuiWindow::GUI, table);
        let owner = Object::new(0x510).u64(TRADE_ROOT, root.at() as u64);
        let idler = Object::new(0x1418).points_to(TRADE_VIEW, owner);
        assert!(live(m, idler.at(), View::Trade).unwrap().is_none());
        assert!(close_map_panels(m, idler.at()).unwrap());
        assert_eq!(m.u8(root.at() + GuiWindow::OPEN).unwrap(), 0);
        assert!(!close_map_panels(m, idler.at()).unwrap());
    }

    #[test]
    fn trade_overlay_lifts_by_trade_window_height_and_resets_to_base_position() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        const RECORDED_POS: usize = 0x10;
        extern "C" fn set_pos(window: usize, packed: usize) {
            unsafe { *((window + RECORDED_POS) as *mut u64) = packed as u64 };
        }
        extern "C" fn get_size(_window: usize, out: *mut [i32; 2]) -> *mut [i32; 2] {
            unsafe { out.write([980, 490]) };
            out
        }
        let image = Image::new();
        let w = WidgetPass::new(image.memory(), &|| true);
        let overlay_vtbl = Object::new(WINDOW_SET_POS + 8).u64(WINDOW_SET_POS, set_pos as *const () as u64);
        let base_packed = (10u32 as u64) | ((2100u32 as u64) << 32);
        let overlay = Object::new(OVERLAY_BASE_POS + 8).u64(0, overlay_vtbl.at() as u64).u64(OVERLAY_BASE_POS, base_packed);
        let trade_vtbl = Object::new(WINDOW_GET_SIZE + 8).u64(WINDOW_GET_SIZE, get_size as *const () as u64);
        let trade_root = Object::new(0x100).u64(0, trade_vtbl.at() as u64);
        lift_overlay(&w, overlay.at(), trade_root.at()).unwrap();
        let expected_lifted = (10u32 as u64) | ((1610u32 as u64) << 32);
        assert_eq!(w.m.u64(overlay.at() + RECORDED_POS), Ok(expected_lifted));
        reset_overlay(&w, overlay.at()).unwrap();
        assert_eq!(w.m.u64(overlay.at() + RECORDED_POS), Ok(base_packed));
    }

    #[test]
    fn native_mode_precedes_any_projection() {
        assert!(native(true, true));
        assert!(native(true, false));
        assert!(native(false, false));
        assert!(!native(false, true));
    }

    #[test]
    fn switching_within_an_open_map_panel_family_does_not_replay_slide_open() {
        use eu4_harmony_core_native::{objects::gui::window_gui, test_image::Image, test_image::Object};
        extern "C" fn hide_gui(gui: usize) -> usize {
            let root = gui - GuiWindow::GUI;
            (Memory { base: 0 }).write(root + GuiWindow::OPEN, &[0]).unwrap();
            0
        }
        extern "C" fn hide_root(window: usize) {
            let m = Memory { base: 0 };
            m.write(window + GuiWindow::OPEN, &[0]).unwrap();
        }
        extern "C" fn slide_hide(window: usize, _animate: usize) {
            let m = Memory { base: 0 };
            m.write(window + GuiWindow::SLIDE_STATE, &GuiWindow::SLIDE_CLOSING.to_ne_bytes()).unwrap();
        }
        extern "C" fn set_pos(_window: usize, _packed: usize) {}
        let _lock = panels::test_publication_lock();
        panels::panel_bus().install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(panels::Tag(1))).unwrap();
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
        let image = Image::new();
        let gui_mgr = Object::new(0x1000);
        image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, gui_mgr.at() as u64);
        image.i32(OTHER_CAMERA, 0);
        let m = image.memory();

        let win_vtbl = Object::new(GuiWindow::SLIDE_HIDE_ROOT + 8)
            .u64(WINDOW_SET_POS, set_pos as *const () as u64)
            .u64(GuiWindow::HIDE_ROOT, hide_root as *const () as u64)
            .u64(GuiWindow::SLIDE_HIDE, slide_hide as *const () as u64)
            .u64(GuiWindow::SLIDE_HIDE_ROOT, slide_hide as *const () as u64);
        let gui_vtbl =
            Object::new(window_gui::HIDE.max(0x108) + 8).u64(window_gui::HIDE, hide_gui as *const () as u64).u64(0x108, hide_gui as *const () as u64);

        let province_root = Object::new(0xb00).u64(0, win_vtbl.at() as u64).u8(GuiWindow::OPEN, 1).u64(GuiWindow::GUI, gui_vtbl.at() as u64);
        let colony_root = Object::new(0xb00).u64(0, win_vtbl.at() as u64).u8(GuiWindow::OPEN, 0).u64(GuiWindow::GUI, gui_vtbl.at() as u64);
        let trade_root = Object::new(0xb00).u64(0, win_vtbl.at() as u64).u8(GuiWindow::OPEN, 1).u64(GuiWindow::GUI, gui_vtbl.at() as u64);
        let siege_root = Object::new(0xb00).u64(0, win_vtbl.at() as u64).u8(GuiWindow::OPEN, 1).u64(GuiWindow::GUI, gui_vtbl.at() as u64);

        let colony_owner = Object::new(COLONY_SELECTION + 8).u64(COLONY_ROOT, colony_root.at() as u64).u64(COLONY_SELECTION, 100);
        let province_owner = Object::new(PROVINCE_SELECTION + 8)
            .u64(PROVINCE_ROOT, province_root.at() as u64)
            .u64(PROVINCE_SELECTION, 100)
            .u64(COLONY_VIEW, colony_owner.at() as u64);
        let province_mgr = Object::new(PROVINCE_VIEW + 8).u64(PROVINCE_VIEW, province_owner.at() as u64);
        let trade_owner = Object::new(0x520).u64(TRADE_ROOT, trade_root.at() as u64).u64(TRADE_SELECTION, 300);
        let siege_owner = Object::new(SIEGE_IDLER + 8).u64(0x30, 2).u64(SIEGE_ROOT, siege_root.at() as u64).u64(SIEGE_COMBAT, 400);
        let idler = Object::new(0x10000)
            .u8(SHOW_SIEGE, 1)
            .u64(PROVINCE_MANAGER, province_mgr.at() as u64)
            .u64(TRADE_VIEW, trade_owner.at() as u64)
            .u64(SIEGE_VIEW, siege_owner.at() as u64);
        m.write(siege_owner.at() + SIEGE_IDLER, &idler.at().to_ne_bytes()).unwrap();

        let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
        cancel_open();

        // Province A -> Province B closes Trade and Siege, keeps Province open without re-arming OPENING.
        panels::close_conflicting_panels_keeping(m, idler.at(), Some(panels::KeptMapPanel::Province)).unwrap();
        select_province(m, province_owner.at(), 200, true).unwrap();
        assert_eq!(m.u8(province_root.at() + GuiWindow::OPEN), Ok(1));
        assert_eq!(m.i32(province_root.at() + GuiWindow::SLIDE_STATE), Ok(0));
        assert_eq!(m.ptr(province_owner.at() + PROVINCE_SELECTION), Ok(200));
        assert_eq!(OPENING.get(), None);
        assert_eq!(m.u8(trade_root.at() + GuiWindow::OPEN), Ok(0));
        assert_eq!(m.i32(siege_root.at() + GuiWindow::SLIDE_STATE), Ok(GuiWindow::SLIDE_CLOSING));

        // Colony A -> Colony B keeps Colony open without re-arming OPENING.
        m.write(province_root.at() + GuiWindow::OPEN, &[0]).unwrap();
        m.write(colony_root.at() + GuiWindow::OPEN, &[1]).unwrap();
        m.write(colony_root.at() + GuiWindow::SLIDE_STATE, &0i32.to_ne_bytes()).unwrap();
        panels::close_conflicting_panels_keeping(m, idler.at(), Some(panels::KeptMapPanel::Province)).unwrap();
        select_province(m, province_owner.at(), 201, true).unwrap();
        assert_eq!(m.u8(colony_root.at() + GuiWindow::OPEN), Ok(1));
        assert_eq!(m.i32(colony_root.at() + GuiWindow::SLIDE_STATE), Ok(0));
        assert_eq!(m.ptr(colony_owner.at() + COLONY_SELECTION), Ok(201));
        assert_eq!(OPENING.get(), None);

        // Siege A -> Siege B closes Colony, keeps Siege open without re-arming OPENING.
        m.write(siege_root.at() + GuiWindow::OPEN, &[1]).unwrap();
        m.write(siege_root.at() + GuiWindow::SLIDE_STATE, &0i32.to_ne_bytes()).unwrap();
        panels::close_conflicting_panels_keeping(m, idler.at(), Some(panels::KeptMapPanel::Siege)).unwrap();
        assert_eq!(m.i32(colony_root.at() + GuiWindow::SLIDE_STATE), Ok(GuiWindow::SLIDE_CLOSING));
        assert_eq!(m.u8(siege_root.at() + GuiWindow::OPEN), Ok(1));
        assert_eq!(m.i32(siege_root.at() + GuiWindow::SLIDE_STATE), Ok(0));
        assert_eq!(OPENING.get(), None);
    }
}
