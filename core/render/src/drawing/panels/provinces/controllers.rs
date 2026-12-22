//! The province controller belongs to a wrapper on the map manager. Its
//! existing update observer must still see the normal function return.
use super::*;
use eu4_harmony_core_native::{hooked_memory, mid_hook, replace_hook, speed_up};

const PROVINCE_MANAGER: usize = 0x1220;
const PROVINCE_VIEW: usize = 0x10;
const PROVINCE_ROOT: usize = 0xa0;
const PROVINCE_SELECTION: usize = 0x958;
const COLONY_VIEW: usize = 0x2f0;
const COLONY_ROOT: usize = 0x558;
const COLONY_SELECTION: usize = 0x560;
const SIEGE_VIEW: usize = 0x11b8;
const SIEGE_ROOT: usize = 0x38;
const SIEGE_IDLER: usize = 0x498;
const SHOW_SIEGE: usize = 0x368;
const SIEGE_COMBAT: usize = 0x40;
const SIEGE_SELECTION: usize = 0x48;
const TRADE_VIEW: usize = 0x1228;
const TRADE_ROOT: usize = 0xa0;
const NODE_WINDOW: usize = 0xa8;
const COMPANY_WINDOW: usize = 0xb0;
const TRADE_SELECTION: usize = 0xf8;
const TRADE_SLIDE_CLOSE: usize = 0x50e;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x81d465, "49 8b 8e 20 12 00 00 e8 7f e9 b7 00", "province manager").uses(&[PROVINCE_MANAGER]),
        Point::keep(0x139be29, "48 89 47 10", "province view in manager").uses(&[PROVINCE_VIEW]),
        Point::keep(0x13470e8, "48 8b 89 a0 00 00 00", "province root").uses(&[PROVINCE_ROOT]),
        Point::keep(0x13469ff, "48 8b 8e f0 02 00 00 48 8b 81 58 05 00 00", "colonisation panel and window").uses(&[COLONY_VIEW, COLONY_ROOT]),
        Point::keep(0xe321bf, "48 8b 8e 60 05 00 00", "colonisation selection").uses(&[COLONY_SELECTION]),
        Point::keep(0x814dc9, "49 8b 8d b8 11 00 00 48 85 c9", "siege view").uses(&[SIEGE_VIEW]),
        Point::keep(0x13acac0, "48 8b 41 38", "siege root").uses(&[SIEGE_ROOT]),
        Point::replace_hook(0x13acae0, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "select combat without following its location", &SELECT_SIEGE),
        Point::keep(0x13acafa, "48 8b 81 98 04 00 00 80 b8 68 03 00 00 00", "map permits siege window").uses(&[SIEGE_IDLER, SHOW_SIEGE]),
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
        // The deferred envoy call owns the entry address. Its first
        // instruction only saves rbx in the caller's home space.
        Point::replace_hook(0x13d6125, "48 89 74 24 18 48 89 7c 24 20 55 41 56 41 57", "trade envoy rows", &TRADE_ENVOYS),
        Point::mid_hook_after_call(0x13cd647, "48 8b 8b a0 00 00 00", "trade opening before node name and charts", &OPEN_TRADE).uses(&[TRADE_ROOT]),
        Point::keep(0x13cd64e, "48 8d 15 f3 a3 8e 00", "trade opening looks up cancel"),
        Point::keep(0x13cd6b3, "c6 83 0e 05 00 00 00 48 83 c4 20 5b c3", "trade opening return").uses(&[TRADE_SLIDE_CLOSE]),
        Point::replace_hook(0x13d46a0, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 98 f0 ff ff", "trade country rows", &TRADE_COUNTRIES),
        Point::replace_hook(0x134df00, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20", "state selection refresh", &STATE_SELECTION),
        Point::replace_hook(0x1376420, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "province status refresh", &PROVINCE_STATUS),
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
    native(speed_up::game_path(&crate::drawing::SPEED_UP), panels::uses_ordered_inputs())
}

thread_local! {
    static OPENING:std::cell::Cell<Option<Query>>=const{std::cell::Cell::new(None)};
}
pub(super) fn cancel_open() {
    OPENING.set(None);
}
pub(super) fn reveal(w: &WidgetPass, live: Live) -> Result<()> {
    if OPENING.get() == Some(live.query) {
        let root = live.root.addr();
        match live.query.view {
            View::Province => w.slide_show_root(root)?,
            View::Colony | View::Trade => w.slide_show(root)?,
            View::Siege => {
                w.slide_show(root)?;
                w.call(root, GuiWindow::RAISE_NODE, &[root])?;
            }
        }
        cancel_open();
    }
    Ok(())
}
pub(super) fn close(w: &WidgetPass, live: Live) -> Result<()> {
    let root = live.root.addr();
    if root == 0 {
        return Ok(());
    }
    match live.query.view {
        View::Province => w.set(root, GuiWindow::SLIDE_HIDE_ROOT, &[root, 1]),
        View::Colony => w.set(root, GuiWindow::SLIDE_HIDE, &[root, 1]),
        View::Siege => {
            w.m.write(live.owner + SIEGE_COMBAT, &0usize.to_ne_bytes())?;
            Query::select_siege(0);
            w.set(root, GuiWindow::SLIDE_HIDE_ROOT, &[root, 1])
        }
        View::Trade => {
            if w.m.u8(live.owner + TRADE_SLIDE_CLOSE)? != 0 {
                w.set(root, GuiWindow::SLIDE_HIDE, &[root, 1])
            } else {
                w.window(root, false)
            }
        }
    }
}
pub(super) fn redirect(w: &WidgetPass, live: Live, destination: View) -> Result<()> {
    if live.query.view == View::Province {
        panels::dialogs::rename::flush_places(w.m)?;
    }
    close(w, live)?;
    OPENING.set(Some(live.query.with_view(destination)));
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
    Ok(())
}
pub(super) fn select_province(m: &Memory, owner: usize, reference: usize, show: bool) -> Result<()> {
    if !panels::on_gui_thread() {
        return Ok(());
    }
    let changed = m.ptr(owner + PROVINCE_SELECTION)? != reference;
    let colony = m.ptr(owner + COLONY_VIEW)?;
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let province_root = m.ptr(owner + PROVINCE_ROOT)?;
    let colony_root = if colony != 0 { m.ptr(colony + COLONY_ROOT)? } else { 0 };
    if reference == 0 || !show {
        panels::dialogs::rename::flush_places(m)?;
        cancel_open();
        w.slide_hide_root(province_root)?;
        w.slide_hide(colony_root)?;
    } else if changed {
        panels::dialogs::rename::flush_places(m)?;
        cancel_open();
        w.hide_root(province_root)?;
        w.slide_hide(colony_root)?;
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
        panels::staged::bump_gui_reuse_epoch();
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
    Query::select_siege(combat);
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
    panels::staged::bump_gui_reuse_epoch();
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
fn choose_trade(owner: usize, node: usize) -> Result<()> {
    if !panels::on_gui_thread() {
        return Ok(());
    }
    let m = hooked_memory();
    m.write(owner + TRADE_SELECTION, &node.to_ne_bytes())?;
    if m.ptr(owner + TRADE_ROOT)? == 0 {
        let root = m.ptr(owner + NODE_WINDOW)?;
        m.write(owner + TRADE_ROOT, &root.to_ne_bytes())?;
    }
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
    Ok(())
}
replace_hook! {
    SELECT_TRADE(ctx)=>{
        if bypass(){return Replace::Original}
        if let Err(e)=choose_trade(ctx.rcx,ctx.rdx){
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
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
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
refresh!(STATE_SELECTION, 0);
refresh!(TRADE_COUNTRIES, 0);
refresh!(TRADE_SORT, 0);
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

pub(super) fn live(m: &Memory, idler: usize, view: View) -> Result<Option<Live>> {
    if idler == 0 {
        return Ok(None);
    }
    let (owner, root, selection) = match view {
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
                (parent, PROVINCE_ROOT, PROVINCE_SELECTION)
            } else {
                (m.ptr(parent + COLONY_VIEW)?, COLONY_ROOT, COLONY_SELECTION)
            }
        }
        View::Siege => (m.ptr(idler + SIEGE_VIEW)?, SIEGE_ROOT, SIEGE_COMBAT),
        View::Trade => (m.ptr(idler + TRADE_VIEW)?, TRADE_ROOT, TRADE_SELECTION),
    };
    if owner == 0 {
        return Ok(None);
    }
    let root = m.ptr(owner + root)?;
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 {
        return Ok(None);
    }
    // Read the controller field once. Never follow the selected reference.
    let reference = m.ptr(owner + selection)?;
    if view == View::Siege {
        Query::select_siege(reference);
    }
    let Some(query) = Query::selected(view, reference) else { return Ok(None) };
    let native_open = m.u8(root + GuiWindow::OPEN)? != 0 && m.i32(root + GuiWindow::SLIDE_STATE)? != GuiWindow::SLIDE_CLOSING;
    if OPENING.get() != Some(query) && !panels::displayed_open(root, native_open) {
        return Ok(None);
    }
    Ok(Some(Live { owner, root: HostWindowId::from_addr(root), query }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_mode_precedes_any_projection() {
        assert!(native(true, true));
        assert!(native(true, false));
        assert!(native(false, false));
        assert!(!native(false, true));
    }
}
