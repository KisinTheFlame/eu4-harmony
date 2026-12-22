//! Both providers return a tooltip in caller-owned storage. The unit view
//! dispatches to the card and single panel before the latter's own provider.
use super::*;
use eu4_harmony_core_native::{
    containers, game_heap, game_string, hooked_memory, mid_hook,
    objects::{
        application::globals::APP,
        campaign::{classes, functions::CLOSE_PANELS},
        Application, ArmyPanel, InGameIdler, UnitView,
    },
    points::GameFunction,
    replace_hook,
};
use eu4_harmony_core_world::domain::units::MAX_SELECTED;
use panels::provinces::{OPEN_SIEGE, SIEGE_VIEW};

const SELECTION_VIEW: usize = 0x5ba0;
const BATTLE_VIEW: usize = 0x11b0;
const MACROBUILDER: usize = 0x1100;
const SINGLE_PANEL: usize = 0x18;
const INTERFACE_SHOWN: usize = 0x48;
const SINGLE_ALLOWED: usize = 0x4a;
const CAN_DISPLAY: GameFunction<1> = GameFunction::at(0x22a720);
const CREATE_COMBAT: GameFunction<3> = GameFunction::at(0x1046850);
const HIDE_SIEGE: GameFunction<2> = GameFunction::at(0x13ad390);
const HIDE_TRADE: GameFunction<2> = GameFunction::at(0x13cd6c0);
const COMMANDERS: usize = 0x220;
const COMBAT_CLASS: usize = 0x1d51ab0;

pub(super) fn ordered() -> bool {
    project(eu4_harmony_core_native::speed_up::game_path(&crate::drawing::SPEED_UP), panels::uses_ordered_inputs)
}
fn project(game_path: bool, ordered: impl FnOnce() -> bool) -> bool {
    !game_path && ordered()
}

#[cfg(test)]
#[test]
fn game_path_does_not_enter_the_publication_pass() {
    assert!(!project(true, || panic!("unexpected executor lookup")));
    assert!(!project(false, || false));
    assert!(project(false, || true));
}

#[cfg(test)]
#[test]
fn controller_binds_one_unit_without_native_cards_or_an_open_bar() {
    use eu4_harmony_core_native::test_image::{Image, Object};
    eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    let m = image.memory();
    let unit = Object::new(0xd0).u64(0, m.at(classes::FLEET) as u64).u64(0xc8, 1);
    let fleet = unit.at();
    let selection = Object::new(0x60).list(0x28, vec![(Object::new(8), false), (unit, false)]);
    let panel = Object::new(0x50);
    let bar = Object::new(0x600);
    let view = Object::new(0x240)
        .u64(0, m.at(classes::UNIT_VIEW) as u64)
        .u64(SINGLE_PANEL, panel.at() as u64)
        .u64(UnitView::SELECTION_BAR, bar.at() as u64)
        .u8(INTERFACE_SHOWN, 1)
        .u8(SINGLE_ALLOWED, 1);
    let idler = Object::new(SELECTION_VIEW + 8).points_to(SELECTION_VIEW, view).u64(InGameIdler::SELECTION, selection.at() as u64);
    let hosts = Windows::host_state(m, idler.at()).unwrap();
    assert!(hosts.interface_shown && hosts.single_allowed);
    assert_eq!(hosts.bar_root, bar.at());
    assert_eq!(Windows::get(m, idler.at()).unwrap(), Windows::default());
    sync_selection_views(m, idler.at(), SelectionSync::Frame).unwrap();
    assert_eq!(m.ptr(panel.at() + ArmyPanel::ARMY).unwrap(), fleet);
    selection.set(0x40, &[1]);
    sync_selection_views(m, idler.at(), SelectionSync::Deselect).unwrap();
    assert_eq!(m.ptr(panel.at() + ArmyPanel::ARMY).unwrap(), 0);
}

// The selection bar also receives hovers from its child panels. A scripted
// control retains its own host and scope from the displayed publication.
fn hover(owner: usize, offset: usize, out: usize, hit: usize) -> usize {
    if !panels::on_gui_thread() || hit == 0 {
        return tooltips::empty(out);
    }
    let id = DisplayedObjectId::from_addr(hit);
    if tooltips::lookup(id).is_none() {
        if let Some(binding) = scripted::bound_scripted_control(id) {
            let out = tooltips::empty(out);
            if binding.visible {
                let m = eu4_harmony_core_native::hooked_memory();
                let _ = crate::drawing::tooltip::host_window_hover(&m, binding.host_window, out, id, binding.scope);
            }
            return out;
        }
    }
    tooltips::owner_hover(owner, offset, out, hit, None)
}

macro_rules! refresh {
    ($name:ident) => {
        replace_hook! {$name(ctx)=>{
            if !ordered(){return Replace::Original;}
            ctx.rax=0;
            Replace::Return
        }}
    };
}
refresh!(SINGLE);
refresh!(CARD);
refresh!(BUILD);
refresh!(RECRUIT);
refresh!(LEADERS);
refresh!(REORGANIZE);
refresh!(SUPPRESS);
refresh!(CARPET);
replace_hook! {CARD_HELP(ctx)=>{
    if !ordered(){return Replace::Original;}
    ctx.rax=hover(ctx.rcx,0xba8,ctx.rdx,ctx.r8);
    Replace::Return
}}
refresh!(UNITS);
refresh!(CARD_LEADERS);
refresh!(FIRST_UNIT);
refresh!(SHOW_SINGLE);
refresh!(SELECTION_BAR);
refresh!(COMBAT);
refresh!(BATTLE_HEADER);
refresh!(SHIP);
refresh!(NAVAL_ROWS);
// Retain template creation and the close button receiver. Both stretches
// begin by asking the bound battle for its type, before building its rows.
macro_rules! battle_binding {
    ($name:ident,$native:expr,$next:expr) => {
        mid_hook! {
            $name(ctx)->Native=$native,Projected=$next=>{
                if !ordered(){
                    // Replay the two displaced loads only for the original path.
                    unsafe {
                        ctx.rcx=*((ctx.rsi+0x30) as *const usize);
                        ctx.rax=*(ctx.rcx as *const usize);
                    }
                    return Exit::Native;
                }
                Exit::Projected
            }
        }
    };
}
battle_binding!(BATTLE_OPEN, 0x10473b1, 0x1047918);
battle_binding!(BATTLE_LAYOUT, 0x1047949, 0x1047bee);
refresh!(BATTLE_SIDE);
replace_hook! {UNIT_HELP(ctx)=>{
    if !ordered(){return Replace::Original;}
    ctx.rax=hover(ctx.rcx,UnitView::SELECTION_BAR,ctx.rdx,ctx.r8);
    Replace::Return
}}
replace_hook! {COMBAT_HELP(ctx)=>{
    if !ordered(){return Replace::Original;}
    ctx.rax=hover(ctx.rcx,0x28,ctx.rdx,ctx.r8);
    Replace::Return
}}

fn ptr(m: &Memory, base: usize, offset: usize) -> Result<usize> {
    if base == 0 {
        Ok(0)
    } else {
        m.ptr(base + offset)
    }
}

fn owner(m: &Memory, idler: usize, offset: usize, class: usize) -> usize {
    ptr(m, idler, offset).ok().filter(|&p| p != 0 && m.ptr(p) == Ok(m.at(class))).unwrap_or(0)
}

fn open(m: &Memory, root: usize) -> Result<bool> {
    Ok(root != 0 && m.u8(root + GuiWindow::OPEN)? != 0)
}

fn window(m: &Memory, owner: usize, offset: usize, only_visible: bool) -> Result<usize> {
    let root = ptr(m, owner, offset)?;
    Ok(if root != 0 && m.u8(root + GuiWindow::DEAD)? == 0 && (!only_visible || panels::displayed_open(root, open(m, root)?)) { root } else { 0 })
}

pub(super) fn hide_single(pass: &WidgetPass, single: usize) -> Result<()> {
    if single != 0 {
        pass.window(pass.subwindow(single, b"attach_unit_window")?, false)?;
        pass.window(single, false)?;
    }
    Ok(())
}

fn bind_army(m: &Memory, panel: usize, unit: usize) -> Result<()> {
    if panel != 0 {
        m.write(panel + ArmyPanel::ARMY, &unit.to_le_bytes())?;
    }
    Ok(())
}

fn clear_units_with(m: &Memory, view: usize, pass: &WidgetPass<'_>) -> Result<()> {
    let panel = ptr(m, view, SINGLE_PANEL)?;
    bind_army(m, panel, 0)?;
    if panels::on_gui_thread() {
        pass.window(window(m, ptr(m, view, 0x10)?, 0, false)?, false)?;
        pass.window(window(m, ptr(m, view, COMMANDERS)?, 8, false)?, false)?;
        hide_single(pass, window(m, panel, ArmyPanel::WINDOW, false)?)?;
        pass.window(window(m, view, UnitView::SELECTION_BAR, false)?, false)?;
    }
    Ok(())
}

fn clear_units(m: &Memory, view: usize) -> Result<()> {
    clear_units_with(m, view, &WidgetPass::new(m, &ordered))
}

pub(super) fn teardown(m: &Memory, known_idler: usize, state: &mut super::State) {
    let current = m.ptr(m.at(APP)).and_then(|app| if app == 0 { Ok(0) } else { m.ptr(app + Application::CURRENT_IDLER) }).unwrap_or(0);
    let idler = [current, known_idler].into_iter().find(|&p| p != 0 && m.ptr(p) == Ok(m.at(classes::MAP_MANAGER))).unwrap_or(0);
    let valid = || true;
    let pass = WidgetPass::new(m, &valid);
    for &popup in state.pickers.values() {
        if popup != 0 && m.u8(popup + GuiWindow::DEAD) == Ok(0) {
            let _ = pass.window(popup, false);
        }
    }
    if idler != 0 {
        if let Ok(existing) = Windows::roots_for(m, idler, false) {
            for (&root, host) in &mut state.hosts {
                if existing.roots().any(|w| w == root) {
                    let _ = host.retire_lists(m);
                }
            }
        }
        let view = owner(m, idler, SELECTION_VIEW, classes::UNIT_VIEW);
        if view != 0 {
            let _ = clear_units_with(m, view, &pass);
        }
    }
}

replace_hook! {CLEAR_UNITS(ctx)=>{
    if !ordered(){return Replace::Original;}
    if let Err(e) = clear_units(&hooked_memory(), ctx.rcx) {
        log_once!("drawing: could not clear unit windows: {e}");
    }
    ctx.rax=0;
    Replace::Return
}}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SelectionSync {
    Select,
    Deselect,
    Frame,
}

fn move_chat(m: &Memory, idler: usize, selecting: bool) -> Result<()> {
    let root = m.ptr(idler + 0x1178)?;
    if root != 0 {
        let list = game_string::with_string(m, b"chat_list", |name| m.call(m.vslot(root, GuiWindow::FIND_LIST_BOX)?, &[root, name]))?;
        if list != 0 {
            let position = if selecting { 0x15e | ((m.u32(idler + 0x143c)? as usize) << 32) } else { m.u64(idler + 0x1438)? as usize };
            m.call(m.vslot(list, 0x90)?, &[list, position])?;
        }
    }
    Ok(())
}

fn close_trade(m: &Memory, idler: usize) -> Result<()> {
    let base = ptr(m, m.ptr(idler + 0x1220)?, 8)?;
    let trade = ptr(m, base, 0x1228)?;
    if open(m, ptr(m, trade, 0xa0)?)? {
        HIDE_TRADE.call(m, [trade, 0])?;
    }
    Ok(())
}

fn close_conflicts(m: &Memory, idler: usize) -> Result<()> {
    close_trade(m, idler)?;
    panels::close_country_pages(m, idler)?;
    CLOSE_PANELS.call(m, [idler])?;
    Ok(())
}

fn sync_combat(m: &Memory, idler: usize, units: &[usize]) -> Result<()> {
    let combat = m.ptr(idler + BATTLE_VIEW)?;
    let prev_combat = ptr(m, combat, 0x30)?;
    let siege = m.ptr(idler + SIEGE_VIEW)?;
    let prev_siege = if open(m, ptr(m, siege, 0x38)?)? { m.ptr(siege + 0x40)? } else { 0 };
    let mut first_battle = 0;
    let mut first_siege = 0;
    for &unit in units {
        if first_battle == 0 {
            first_battle = m.ptr(unit + 0xc0)?;
        }
        if first_siege == 0 {
            first_siege = m.ptr(unit + 0xc8)?;
        }
    }
    if prev_combat != first_battle {
        if combat != 0 {
            m.call(m.vslot(combat, 0)?, &[combat, 1])?;
            m.write(idler + BATTLE_VIEW, &0usize.to_le_bytes())?;
        }
        if first_battle != 0 && CAN_DISPLAY.call(m, [first_battle])? as u8 != 0 {
            let mem = game_heap::new(m, 0x168)?;
            if mem == 0 {
                return Err("could not allocate combat view".into());
            }
            let view = CREATE_COMBAT.call(m, [mem, first_battle, idler])?;
            m.write(idler + BATTLE_VIEW, &view.to_le_bytes())?;
            let root = ptr(m, view, 0x28)?;
            if root != 0 {
                m.call(m.vslot(root, 0x60)?, &[root])?;
            }
            close_conflicts(m, idler)?;
        }
    }
    let want_siege = if m.ptr(idler + BATTLE_VIEW)? == 0 { first_siege } else { 0 };
    // At 0x8203c8 the game skips both closing and opening if there was no siege.
    if prev_siege != 0 && prev_siege != want_siege {
        let siege = m.ptr(idler + SIEGE_VIEW)?;
        if siege != 0 {
            HIDE_SIEGE.call(m, [siege, 1])?;
            if want_siege != 0 && CAN_DISPLAY.call(m, [want_siege])? as u8 != 0 && units.len() == 1 && m.u8(idler + 0x368)? != 0 {
                OPEN_SIEGE.call(m, [siege, want_siege])?;
                close_conflicts(m, idler)?;
            }
        }
    }
    if !units.is_empty() {
        close_trade(m, idler)?;
    }
    Ok(())
}

// Only the controller carries native unit pointers. Managed rows have no card fields.
fn sync_selection_views(m: &Memory, idler: usize, mode: SelectionSync) -> Result<()> {
    let selection = m.ptr(idler + InGameIdler::SELECTION)?;
    if selection == 0 {
        return Ok(());
    }
    let view = owner(m, idler, SELECTION_VIEW, classes::UNIT_VIEW);
    let panel = ptr(m, view, SINGLE_PANEL)?;
    if m.u8(selection + 0x40)? != 0 {
        return bind_army(m, panel, 0);
    }
    let mut units = Vec::new();
    for node in containers::nodes(m, selection + 0x28, MAX_SELECTED)? {
        if node.item != 0 {
            let class = m.ptr(node.item)?;
            if class == m.at(classes::ARMY) || class == m.at(classes::FLEET) {
                units.push(node.item);
            }
        }
    }
    bind_army(m, panel, if let [unit] = units.as_slice() { *unit } else { 0 })?;
    match mode {
        SelectionSync::Select => {
            if m.u8(selection + 0x41)? != 0 {
                return Ok(());
            }
            move_chat(m, idler, true)?;
            let siege = m.ptr(idler + SIEGE_VIEW)?;
            if siege != 0 {
                if units.len() > 1 && open(m, m.ptr(siege + 0x38)?)? {
                    HIDE_SIEGE.call(m, [siege, 1])?;
                }
                m.write(siege + 0x40, &0usize.to_le_bytes())?;
            }
            if units.len() != 1 {
                return Ok(());
            }
        }
        SelectionSync::Deselect if units.is_empty() => move_chat(m, idler, false)?,
        _ => {}
    }
    if view != 0 {
        sync_combat(m, idler, &units)?;
    }
    Ok(())
}

fn select_unit(m: &Memory, idler: usize) -> Result<()> {
    if open(m, ptr(m, m.ptr(idler + MACROBUILDER)?, 0x30)?)? {
        return Ok(());
    }
    sync_selection_views(m, idler, SelectionSync::Select)
}

macro_rules! gui_update {
    ($name:ident, $update:expr) => {
        replace_hook! {$name(ctx)=>{
            if !ordered(){return Replace::Original;}
            if panels::on_gui_thread() {
                if let Err(e) = ($update)(&hooked_memory(),ctx.rcx) {
                    log_once!("drawing: unit selection update failed: {e}");
                }
            }
            ctx.rax=0;
            Replace::Return
        }}
    };
}
gui_update!(HIDE_SINGLE, |m: &Memory, panel| hide_single(&WidgetPass::new(m, &ordered), window(m, panel, ArmyPanel::WINDOW, false)?));
gui_update!(SELECT_UNIT, select_unit);
gui_update!(DESELECT_UNIT, |m, idler| sync_selection_views(m, idler, SelectionSync::Deselect));
gui_update!(UNIT_VIEWS, |m, idler| sync_selection_views(m, idler, SelectionSync::Frame));

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0x1476150, "48 83 ec 28 48 8b 49 30 48 85 c9 74 53 48 8b 01", "Hide native card leader windows", &CARD_LEADERS),
        Point::replace_hook(0x1475360, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 40", "Read the first native unit card", &FIRST_UNIT),
        Point::replace_hook(0x1453790, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 40", "Show the single panel from published selection", &SHOW_SINGLE),
        Point::replace_hook(
            0x1453970,
            "48 89 5c 24 08 57 48 83 ec 40 48 8b f9 48 8b 41 38",
            "Hide the single panel without clearing managed rows",
            &HIDE_SINGLE,
        ),
        Point::replace_hook(0x1475830, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8b 49 30", "Clear unit windows without clearing managed rows", &CLEAR_UNITS),
        Point::replace_hook(0x831330, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 56 48 83 ec 40", "Select a unit without creating a native card", &SELECT_UNIT),
        Point::replace_hook(0x8315f0, "40 53 48 83 ec 40 48 8b d9 48 8b 89 a0 5b 00 00", "Deselect a unit without removing managed rows", &DESELECT_UNIT),
        Point::replace_hook(0x8201c0, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 54 41 56 41 57", "Synchronize combat and siege from selected units", &UNIT_VIEWS),
        Point::keep(CAN_DISPLAY, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 54 41 56", "Check battle or siege participants"),
        Point::keep(CREATE_COMBAT, "4c 8b dc 49 89 5b 10 49 89 6b 18 49 89 73 20", "Construct the combat view"),
        Point::keep(HIDE_SIEGE, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 0f b6 fa", "Hide the siege view"),
        Point::keep(HIDE_TRADE, "48 89 5c 24 10 57 48 83 ec 20 48 8b 81 80 02 00 00", "Hide the trade node view"),
        Point::keep(0x147463d, "80 7e 4a 00", "Single panel allowed").uses(&[SINGLE_ALLOWED]),
        Point::keep(0x1474674, "80 7e 48 00", "Unit interface shown").uses(&[INTERFACE_SHOWN]),
        Point::keep(0x831348, "48 8b 81 00 11 00 00 48 85 c0 74 11 48 8b 40 30", "Macrobuilder window during unit selection").uses(&[MACROBUILDER, 0x30]),
        Point::keep(0x831472, "80 79 41 00", "Selection in progress").uses(&[0x41]),
        Point::keep(0x8201f0, "80 78 40 00", "Selection being cleared").uses(&[0x40]),
        Point::keep(0x8314b4, "48 8b 8d 78 11 00 00 48 8b 01 4c 8b 80 a8 01 00 00", "Chat list lookup").uses(&[0x1178, GuiWindow::FIND_LIST_BOX]),
        Point::keep(0x831500, "4c 8b 81 90 00 00 00 8b 8d 3c 14 00 00 c7 44 24 60 5e 01 00 00", "Chat position beside unit windows").uses(&[0x90, 0x143c]),
        Point::keep(0x8316af, "48 8b 93 38 14 00 00", "Original chat position").uses(&[0x1438]),
        Point::keep(0x8202c0, "4c 8b 81 c0 00 00 00 4d 85 c0 74 07 48 85 f6 49 0f 44 f0 4c 8b 81 c8 00 00 00", "Unit battle and siege").uses(&[0xc0, 0xc8]),
        Point::keep(0x82032b, "b9 68 01 00 00 e8 9f 2f 21 01", "Combat view allocation"),
        Point::keep(0x820350, "48 8b 48 28 48 8b 01 ff 50 60", "Show the combat window").uses(&[0x28, 0x60]),
        Point::keep(0x8204a6, "48 8b 43 08 48 8b 88 28 12 00 00 48 8b 81 a0 00 00 00", "Trade window through the province manager").uses(&[8, 0x1228, 0xa0]),
        Point::keep(0x1047918, "48 8b 4e 28 48 8b 01 48 8d 15 6a f5 c6 00 ff 50 68", "Combat close receiver"),
        Point::keep(0x1047bee, "4c 8d 9c 24 a0 00 00 00 49 8b 5b 38 49 8b 73 40 49 8b e3 41 5f 41 5e 41 5c 5f 5d c3", "Return after combat window setup"),
        Point::mid_hook_after_call(0x10473aa, "48 8b 4e 30 48 8b 01", "Defer battle layout to the displayed sides", &BATTLE_OPEN),
        Point::mid_hook_after_call(0x1047942, "48 8b 4e 30 48 8b 01", "Defer battle details to the displayed sides", &BATTLE_LAYOUT),
        Point::replace_hook(0x10489a0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "Refresh naval battle rosters", &NAVAL_ROWS),
        Point::replace_hook(0x1048240, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Refresh naval combat row", &SHIP),
        Point::replace_hook(0x1051a90, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Refresh combat header", &BATTLE_HEADER),
        Point::replace_hook(0x1051fd0, "48 8b c4 4c 89 40 18 48 89 50 10 48 89 48 08", "Refresh battle side", &BATTLE_SIDE),
        Point::keep(0x14666c3, "4c 39 a1 a8 0b 00 00", "Unit card root").uses(&[0xba8]),
        Point::replace_hook(0x14563c0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "Refresh selected unit", &SINGLE),
        Point::replace_hook(0x1466690, "48 8b c4 48 89 58 20 55 56 57 41 54 41 55 41 56 41 57", "Refresh unit card", &CARD),
        Point::replace_hook(0x1456070, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 20 57", "Refresh reinforcement buttons", &BUILD),
        Point::replace_hook(0x1456b40, "48 89 54 24 10 55 53 56 57 41 54 41 55 41 56 41 57", "Recruit from published choices", &RECRUIT),
        Point::replace_hook(0x145f490, "48 89 4c 24 08 53 55 56 57 41 54 41 55 41 56 41 57", "Refresh leader choices", &LEADERS),
        Point::replace_hook(0x145c460, "4c 8b dc 53 48 83 ec 30 48 8b 81 d8 02 00 00", "Refresh reorganization rows", &REORGANIZE),
        Point::replace_hook(0x1462eb0, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "Refresh suppression areas", &SUPPRESS),
        Point::replace_hook(0x1463cc0, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "Refresh siege areas", &CARPET),
        Point::replace_hook(0x146a400, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 54 41 55 41 56 41 57", "Displayed unit card help", &CARD_HELP),
        Point::keep(0x14741d0, "48 8b 49 10", "Reorganization view").uses(&[0x10]),
        Point::keep(0x1458e5b, "48 89 03", "Reorganization root").uses(&[0]),
        Point::keep(0x147178d, "48 8d 05 ac 5d 91 00", "Unit view class").uses(&[classes::UNIT_VIEW]),
        Point::keep(0x1046901, "48 8d 05 a8 b1 d0 00", "Combat view class").uses(&[COMBAT_CLASS]),
        Point::keep(0x148230e, "48 8b 98 a0 5b 00 00", "Selected unit view").uses(&[SELECTION_VIEW]),
        Point::keep(0x14741f1, "48 8b 4f 18 48 85 c9 74 14 48 8b 41 38", "Single panel window").uses(&[0x18, ArmyPanel::WINDOW]),
        Point::keep(0x14743bd, "48 8b 8f 20 02 00 00 48 85 c9 74 12 48 8b 41 08", "Leader selection window").uses(&[COMMANDERS, 8]),
        Point::keep(0x814d86, "49 8b 8d b0 11 00 00", "Combat view").uses(&[BATTLE_VIEW]),
        Point::keep(0x1047010, "48 89 46 28", "Combat window").uses(&[0x28]),
        Point::keep(0x1049740, "48 8b 41 30", "Displayed combat binding").uses(&[0x30]),
        Point::replace_hook(0x14741c0, "48 89 5c 24 18 56 57 41 56 48 83 ec 20 48 8b f9", "Update unit windows from published selection", &UNITS),
        Point::replace_hook(
            0x1474b50,
            "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 40 f3 0f 10 81 3c 02 00 00",
            "Update unit selection bar from published cards",
            &SELECTION_BAR,
        ),
        Point::replace_hook(0x1471ee0, "48 89 5c 24 18 4c 89 4c 24 20 48 89 54 24 10", "Displayed unit help", &UNIT_HELP),
        Point::replace_hook(0x1049720, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "Update combat from published sides", &COMBAT),
        Point::replace_hook(0x104e3b0, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 54 41 55", "Displayed combat help", &COMBAT_HELP),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Windows {
    pub reorg: usize,
    pub bar: usize,
    pub single: usize,
    pub leaders: usize,
    pub combat: usize,
    pub binding: Option<ViewBinding>,
}
pub(super) struct HostState {
    pub bar_root: usize,
    pub army_panel: usize,
    pub single_root: usize,
    pub interface_shown: bool,
    pub single_allowed: bool,
    pub macrobuilder_open: bool,
    pub siege_open: bool,
}

impl Windows {
    pub fn host_state(m: &Memory, idler: usize) -> Result<HostState> {
        let view = owner(m, idler, SELECTION_VIEW, classes::UNIT_VIEW);
        let army_panel = ptr(m, view, SINGLE_PANEL)?;
        Ok(HostState {
            bar_root: window(m, view, UnitView::SELECTION_BAR, false)?,
            army_panel,
            single_root: window(m, army_panel, ArmyPanel::WINDOW, false)?,
            interface_shown: view != 0 && m.u8(view + INTERFACE_SHOWN)? != 0,
            single_allowed: view != 0 && m.u8(view + SINGLE_ALLOWED)? != 0,
            macrobuilder_open: window(m, m.ptr(idler + MACROBUILDER)?, 0x30, true)? != 0,
            siege_open: window(m, m.ptr(idler + SIEGE_VIEW)?, 0x38, true)? != 0,
        })
    }
    pub fn order(m: &Memory, idler: usize) -> Result<Box<[ViewBinding]>> {
        let controller = m.ptr(idler + InGameIdler::SELECTION)?;
        if controller == 0 {
            return Ok(Box::default());
        }
        // Read only the controller's list nodes. Never follow an item.
        Ok(containers::nodes(m, controller + 0x28, MAX_SELECTED)?.into_iter().filter_map(|node| ViewBinding::from_binding(node.item)).collect())
    }
    pub fn get(m: &Memory, idler: usize) -> Result<Self> {
        Self::roots_for(m, idler, true)
    }
    pub fn roots_for(m: &Memory, idler: usize, only_visible: bool) -> Result<Self> {
        let visible = |owner, offset| window(m, owner, offset, only_visible);
        let view = owner(m, idler, SELECTION_VIEW, classes::UNIT_VIEW);
        let combat_view = owner(m, idler, BATTLE_VIEW, COMBAT_CLASS);
        let combat = visible(combat_view, 0x28)?;
        Ok(Self {
            reorg: visible(ptr(m, view, 0x10)?, 0)?,
            bar: visible(view, UnitView::SELECTION_BAR)?,
            single: visible(ptr(m, view, SINGLE_PANEL)?, ArmyPanel::WINDOW)?,
            leaders: visible(ptr(m, view, COMMANDERS)?, 8)?,
            combat,
            binding: if combat == 0 { None } else { ViewBinding::from_binding(ptr(m, combat_view, 0x30)?) },
        })
    }
    pub fn roots(self) -> impl Iterator<Item = usize> {
        [self.bar, self.single, self.leaders, self.combat, self.reorg].into_iter().filter(|&w| w != 0)
    }
    pub fn show_reorg(m: &Memory, idler: usize, show: bool) -> Result<()> {
        Self::subpanel(m, idler, 0x10, 0, show)
    }
    pub fn show_leaders(m: &Memory, idler: usize) -> Result<()> {
        Self::subpanel(m, idler, COMMANDERS, 8, true)
    }
    fn subpanel(m: &Memory, idler: usize, panel: usize, offset: usize, show: bool) -> Result<()> {
        let view = m.ptr(idler + SELECTION_VIEW)?;
        if view == 0 || m.ptr(view)? != m.at(classes::UNIT_VIEW) {
            return Ok(());
        }
        let owner = m.ptr(view + panel)?;
        if owner != 0 {
            let root = m.ptr(owner + offset)?;
            if root != 0 && m.u8(root + GuiWindow::DEAD)? == 0 {
                WidgetPass::new(m, &ordered).window(root, show)?;
            }
        }
        Ok(())
    }
}
