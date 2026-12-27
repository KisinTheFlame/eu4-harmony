//! Both providers return a tooltip in caller-owned storage. The unit view
//! dispatches to the card and single panel before the latter's own provider.
use super::*;
use crate::drawing::publication::{PublishedMapUnit, SiegeIdentity};
use eu4_harmony_core_native::{
    game_heap, game_string, hooked_memory, mid_hook,
    objects::{
        application::globals::APP,
        campaign::{classes, functions::CLOSE_VIEWS},
        Application, ArmyPanel, UnitView,
    },
    points::GameFunction,
    replace_hook,
};
#[cfg(test)]
use panels::provinces::OPEN_SIEGE;
use panels::provinces::{SHOW_SIEGE, SIEGE_VIEW};

const SELECTION_VIEW: usize = 0x5ba0;
const BATTLE_VIEW: usize = 0x11b0;
const MACROBUILDER: usize = 0x1100;
const SINGLE_PANEL: usize = 0x18;
const INTERFACE_SHOWN: usize = 0x48;
const SINGLE_ALLOWED: usize = 0x4a;
const CLOSE_REQUESTED: usize = 0xc0;
const CREATE_COMBAT: GameFunction<3> = GameFunction::at(0x1046850);
const RECRUITING: usize = 0x238;
pub(super) fn recruiting(m: &Memory, idler: usize) -> Result<bool> {
    let view = owner(m, idler, SELECTION_VIEW, classes::UNIT_VIEW);
    Ok(view != 0 && m.i32(view + RECRUITING)? > 0)
}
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
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    use std::cell::Cell;

    fn unit(id: u64, battle: usize, siege: usize) -> PublishedMapUnit {
        PublishedMapUnit {
            id: army(id),
            owner: Tag(1),
            province: crate::drawing::publication::ProvinceId::new(1).unwrap(),
            next_path_province: None,
            in_combat: battle != 0,
            displayable_battle: ViewBinding::from_binding(battle),
            displayable_siege: SiegeIdentity::from_native(siege),
            stack_slot: 1,
            world_pos: [0; 3],
            sort_key: panels::UnitSortKey { regiment_count: 1, strength_milli: 1000 },
            selectable: true,
            embarked: false,
            retreating: false,
            locked: false,
            transport_capacity: 0,
            aboard: Box::default(),
            aboard_complete: true,
        }
    }

    #[test]
    fn battles_follow_gui_order_and_a_siege_requires_one_unit() {
        let units = [unit(1, 0, 10), unit(2, 20, 11), unit(3, 30, 0), unit(4, 0, 10)];
        let views = |selected: &[MapUnitId]| SelectionViews::for_selection(selected, &units);
        assert_eq!(views(&[]), SelectionViews::default());
        assert_eq!(views(&[army(1)]).siege, SiegeIdentity::from_native(10));
        assert_eq!(views(&[army(1), army(4)]).siege, None);
        assert_eq!(views(&[army(2)]).siege, None);
        assert_eq!(views(&[army(1), army(3), army(2)]).battle, units[2].displayable_battle);
    }

    #[test]
    fn selection_views_and_combat_close_need_no_native_unit_list() {
        thread_local! {
            static VIEW: Cell<usize> = const { Cell::new(0) };
            static CLOSE_COUNT: Cell<usize> = const { Cell::new(0) };
        }
        extern "C" fn allocate(_: usize) -> usize {
            VIEW.get()
        }
        extern "C" fn create(view: usize, battle: usize, _: usize) -> usize {
            if battle == 0 {
                view
            } else {
                0
            }
        }
        extern "C" fn destroy(view: usize, release: usize) -> usize {
            if release == 1 && VIEW.get() == view {
                VIEW.set(0);
            }
            0
        }
        extern "C" fn close(_: usize) -> usize {
            CLOSE_COUNT.set(CLOSE_COUNT.get() + 1);
            0
        }
        extern "C" fn open_siege(view: usize, target: usize) -> usize {
            let _ = (Memory { base: 0 }).write(view + 0x40, &target.to_ne_bytes());
            0
        }
        let _guard = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let root = panels::world_executor().install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap().root();
        let image = Image::new();
        let m = image.memory();
        image.function(game_heap::NEW.rva(), allocate as *const ());
        image.function(CREATE_COMBAT.rva(), create as *const ());
        image.function(CLOSE_VIEWS.rva(), close as *const ());
        image.function(OPEN_SIEGE.rva(), open_siege as *const ());
        image.u64(COMBAT_CLASS, destroy as *const () as u64);
        let combat = Object::new(0x168).u64(0, m.at(COMBAT_CLASS) as u64);
        VIEW.set(combat.at());
        CLOSE_COUNT.set(0);
        let siege = Object::new(0x50);
        let panel = Object::new(0x50).u64(ArmyPanel::ARMY, 1);
        let view = Object::new(0x240).u64(0, m.at(classes::UNIT_VIEW) as u64).u64(SINGLE_PANEL, panel.at() as u64);
        let idler = Object::new(SELECTION_VIEW + 8).points_to(SELECTION_VIEW, view).u8(0x368, 1).u64(SIEGE_VIEW, siege.at() as u64);
        let idler = idler.at();
        clear_army_pointer(m, Windows::host_state(m, idler).unwrap().army_panel).unwrap();
        assert_eq!(m.ptr(panel.at() + ArmyPanel::ARMY), Ok(0));
        let units = [unit(1, 0, 5), unit(2, 8, 0)];
        let first = SelectionViews::for_selection(&[army(1)], &units).sync(m, idler, SelectionViews::default()).unwrap();
        assert_eq!(m.ptr(siege.at() + 0x40), Ok(5));
        interaction::select_map_unit(root, army(2));
        let second = SelectionViews::for_selection(&interaction::selected_units(), &units).sync(m, idler, first).unwrap();
        second.sync(m, idler, second).unwrap();
        close_combat(m, idler, root).unwrap();
        assert_eq!(m.ptr(idler + BATTLE_VIEW), Ok(combat.at()));
        assert_eq!(CLOSE_COUNT.get(), 0);
        combat.set(CLOSE_REQUESTED, &[1]);
        close_combat(m, idler, root).unwrap();
        assert_eq!(VIEW.get(), 0);
        assert_eq!(m.ptr(idler + BATTLE_VIEW), Ok(0));
        assert!(interaction::selected_units().is_empty());
        assert_eq!(CLOSE_COUNT.get(), 1);
    }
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
    set_selected_army_id(None);
    if single != 0 {
        pass.window(pass.subwindow(single, b"attach_unit_window")?, false)?;
        pass.window(pass.subwindow(single, b"mission_settings_win")?, false)?;
        pass.slide_hide(single)?;
        pass.window(single, false)?;
    }
    Ok(())
}

pub(super) fn clear_army_pointer(m: &Memory, panel: usize) -> Result<()> {
    if panel != 0 {
        m.write(panel + ArmyPanel::ARMY, &0usize.to_le_bytes())?;
    }
    Ok(())
}

fn clear_units_with(m: &Memory, view: usize, pass: &WidgetPass<'_>) -> Result<()> {
    let panel = ptr(m, view, SINGLE_PANEL)?;
    clear_army_pointer(m, panel)?;
    set_selected_army_id(None);
    if panels::on_gui_thread() {
        pass.window(window(m, ptr(m, view, 0x10)?, 0, false)?, false)?;
        pass.window(window(m, ptr(m, view, COMMANDERS)?, 8, false)?, false)?;
        hide_single(pass, window(m, panel, ArmyPanel::WINDOW, false)?)?;
        pass.window(window(m, view, UnitView::SELECTION_BAR, false)?, false)?;
    }
    Ok(())
}

fn clear_units(m: &Memory, view: usize) -> Result<()> {
    let pass = WidgetPass::new(m, &ordered);
    STATE.with_borrow_mut(|state| state.hide_picker(m, &pass, state.leaders_window))?;
    clear_units_with(m, view, &pass)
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
    let _ = state.hide_picker(m, &pass, state.leaders_window);
    if idler != 0 {
        if let Ok(existing) = Windows::with_picker(m, idler, state.leaders_window, false) {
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
    if !panels::on_gui_thread() {ctx.rax=0;return Replace::Return;}
    if let Err(e) = clear_units(&hooked_memory(), ctx.rcx) {
        log_once!("drawing: could not clear unit windows: {e}");
    }
    ctx.rax=0;
    Replace::Return
}}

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SelectionViews {
    pub battle: Option<ViewBinding>,
    siege: Option<SiegeIdentity>,
    selecting: bool,
}

impl SelectionViews {
    pub fn for_selection(selected: &[MapUnitId], units: &[PublishedMapUnit]) -> Self {
        if selected.is_empty() {
            return Self::default();
        }
        let battle = units
            .iter()
            .filter_map(|u| {
                let binding = u.displayable_battle?;
                Some((selected.iter().position(|id| *id == u.id)?, binding))
            })
            .min_by_key(|&(rank, _)| rank)
            .map(|(_, binding)| binding);
        let siege = match selected {
            [id] if battle.is_none() => units.iter().find(|u| u.id == *id).and_then(|u| u.displayable_siege),
            _ => None,
        };
        Self { battle, siege, selecting: true }
    }

    pub fn sync(mut self, m: &Memory, idler: usize, previous: Self) -> Result<Self> {
        let combat = m.ptr(idler + BATTLE_VIEW)?;
        let change = previous.battle != self.battle;
        if combat != 0 && (change || self.battle.is_none()) {
            destroy_combat(m, idler, combat)?;
        }
        let opening_battle = self.battle.is_some() && (change || combat == 0);
        let siege = m.ptr(idler + SIEGE_VIEW)?;
        if self.siege.is_some() && (siege == 0 || m.u8(idler + SHOW_SIEGE)? == 0) {
            self.siege = None;
        }
        let opening_siege = self.siege.is_some() && previous.siege != self.siege;
        if self.selecting && (!previous.selecting || opening_battle || opening_siege) {
            panels::close_province_panels(m, idler)?;
            panels::close_map_panels(m, idler)?;
            panels::close_country_pages(m, idler)?;
            if opening_battle || opening_siege {
                panels::mechanics::close_all_on_gui(m, idler)?;
                panels::close_extension_panels();
            }
        } else if previous.siege.is_some() && self.siege.is_none() && crate::drawing::interaction::selected_province().is_none() {
            panels::close_map_panels(m, idler)?;
        }
        if opening_battle {
            let mem = game_heap::new(m, 0x168)?;
            if mem == 0 {
                return Err("could not allocate combat view".into());
            }
            // Both battle reads during construction are skipped by BATTLE_OPEN
            // and BATTLE_LAYOUT. Only the page demand needs the opaque binding.
            let view = CREATE_COMBAT.call(m, [mem, 0, idler])?;
            m.write(idler + BATTLE_VIEW, &view.to_le_bytes())?;
            let root = ptr(m, view, 0x28)?;
            if root != 0 {
                m.call(m.vslot(root, 0x60)?, &[root])?;
            }
        }
        if let Some(target) = self.siege.filter(|_| opening_siege) {
            crate::drawing::publication::open_siege(m, siege, target)?;
        }
        if previous.selecting != self.selecting {
            move_chat(m, idler, self.selecting)?;
        }
        Ok(self)
    }
}

fn destroy_combat(m: &Memory, idler: usize, combat: usize) -> Result<()> {
    m.call(m.vslot(combat, 0)?, &[combat, 1])?;
    m.write(idler + BATTLE_VIEW, &0usize.to_le_bytes())
}

thread_local! {
    static COMBAT_DISMISSAL: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

// Only the combat close carries this scope. Other native callers still
// own their usual sequence. Consume it before GUI setters can reenter.
replace_hook! {CLOSE_COMBAT_PANELS(ctx)=>{
    if crate::drawing::gui_queue::effects::close_map(&hooked_memory()){
        ctx.rax=0;
        return Replace::Return;
    }
    if COMBAT_DISMISSAL.get() != Some(ctx.rcx) {
        return Replace::Original;
    }
    COMBAT_DISMISSAL.set(None);
    let m = hooked_memory();
    let idler = ctx.rcx;
    let result = panels::close_province_panels(&m, idler)
        .and_then(|_| panels::close_map_panels(&m, idler))
        .and_then(|_| panels::close_builder_on_gui(&m, idler, true));
    if let Err(e) = result {
        log_once!("drawing: combat dismissal failed: {e}");
    }
    ctx.rax=0;
    Replace::Return
}}

pub(super) fn close_combat(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    let combat = m.ptr(idler + BATTLE_VIEW)?;
    if combat != 0 && m.u8(combat + CLOSE_REQUESTED)? != 0 {
        destroy_combat(m, idler, combat)?;
        interaction::clear_map(m, idler, root)?;
        set_selected_army_id(None);
        COMBAT_DISMISSAL.set(Some(idler));
        // The call at 0x814db5 closes map views. The separate big-panel
        // call at 0x8203b2 can reach the world through the blessings window.
        let result = CLOSE_VIEWS.call(m, [idler]);
        COMBAT_DISMISSAL.set(None);
        result?;
    }
    Ok(())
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
// Selection changes are applied together in the GUI pass. Handle close
// before the map frame can run its native dismissal at 0x814d86.
refresh!(SELECT_UNIT);
refresh!(DESELECT_UNIT);
gui_update!(UNIT_VIEWS, |m, idler| match panels::ordered_root() {
    Some(root) => close_combat(m, idler, root),
    None => Ok(()),
});

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(
            CLOSE_VIEWS,
            "48 89 5c 24 10 57 48 83 ec 20 48 8b 99 80 1b 00 00 48 8b f9",
            "Dismiss map panels after combat without refreshing native selection",
            &CLOSE_COMBAT_PANELS,
        ),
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
        Point::keep(CREATE_COMBAT, "4c 8b dc 49 89 5b 10 49 89 6b 18 49 89 73 20", "Construct the combat view"),
        Point::keep(0x147463d, "80 7e 4a 00", "Single panel allowed").uses(&[SINGLE_ALLOWED]),
        Point::keep(0x1474674, "80 7e 48 00", "Unit interface shown").uses(&[INTERFACE_SHOWN]),
        Point::keep(0x831348, "48 8b 81 00 11 00 00 48 85 c0 74 11 48 8b 40 30", "Macrobuilder window during unit selection").uses(&[MACROBUILDER, 0x30]),
        Point::keep(0x8314b4, "48 8b 8d 78 11 00 00 48 8b 01 4c 8b 80 a8 01 00 00", "Chat list lookup").uses(&[0x1178, GuiWindow::FIND_LIST_BOX]),
        Point::keep(0x831500, "4c 8b 81 90 00 00 00 8b 8d 3c 14 00 00 c7 44 24 60 5e 01 00 00", "Chat position beside unit windows").uses(&[0x90, 0x143c]),
        Point::keep(0x8316af, "48 8b 93 38 14 00 00", "Original chat position").uses(&[0x1438]),
        Point::keep(0x82032b, "b9 68 01 00 00 e8 9f 2f 21 01", "Combat view allocation"),
        Point::keep(0x820350, "48 8b 48 28 48 8b 01 ff 50 60", "Show the combat window").uses(&[0x28, 0x60]),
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
        Point::keep(0x145ef22, "4c 8b 80 18 01 00 00", "Set the leader window tooltip provider").uses(&[0x118]),
        Point::keep(0x1454e44, "83 b9 38 02 00 00 00", "Pending build-to-unit orders").uses(&[RECRUITING]),
        Point::keep(0x14743bd, "48 8b 8f 20 02 00 00 48 85 c9 74 12 48 8b 41 08", "Leader selection window").uses(&[COMMANDERS, 8]),
        Point::keep(0x814d86, "49 8b 8d b0 11 00 00", "Combat view").uses(&[BATTLE_VIEW]),
        Point::keep(0x814d92, "80 b9 c0 00 00 00 00", "Combat view close request").uses(&[CLOSE_REQUESTED]),
        Point::keep(0x814d9b, "48 8b 01 41 bf 01 00 00 00 41 8b d7 ff 10", "Destroy the combat view").uses(&[0]),
        Point::keep(0x1047010, "48 89 46 28", "Combat window").uses(&[0x28]),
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
    pub fn get(m: &Memory, idler: usize) -> Result<Self> {
        Self::with_picker(m, idler, STATE.with_borrow(|s| s.leaders_window), true)
    }
    pub fn with_picker(m: &Memory, idler: usize, picker: usize, only_visible: bool) -> Result<Self> {
        let visible = |owner, offset| window(m, owner, offset, only_visible);
        let view = owner(m, idler, SELECTION_VIEW, classes::UNIT_VIEW);
        let combat_view = owner(m, idler, BATTLE_VIEW, COMBAT_CLASS);
        let combat = visible(combat_view, 0x28)?;
        Ok(Self {
            reorg: visible(ptr(m, view, 0x10)?, 0)?,
            bar: visible(view, UnitView::SELECTION_BAR)?,
            single: visible(ptr(m, view, SINGLE_PANEL)?, ArmyPanel::WINDOW)?,
            leaders: if picker != 0 && m.u8(picker + GuiWindow::DEAD)? == 0 {
                if !only_visible || panels::displayed_open(picker, open(m, picker)?) {
                    picker
                } else {
                    0
                }
            } else {
                visible(ptr(m, view, COMMANDERS)?, 8)?
            },
            combat,
        })
    }
    pub fn roots(self) -> impl Iterator<Item = usize> {
        [self.bar, self.single, self.leaders, self.combat, self.reorg].into_iter().filter(|&w| w != 0)
    }
    pub fn show_reorg(m: &Memory, idler: usize, show: bool) -> Result<()> {
        Self::subpanel(m, idler, 0x10, 0, show)
    }
    pub fn show_leaders(m: &Memory, idler: usize) -> Result<()> {
        let pass = WidgetPass::new(m, &ordered);
        let mut picker = Self::with_picker(m, idler, STATE.with_borrow(|s| s.leaders_window), false)?.leaders;
        if picker == 0 {
            let manager = eu4_harmony_core_native::objects::GuiManager::current(m)?.ok_or("missing GUI manager")?.addr();
            picker = game_string::with_string(m, b"leader_selection_panel", |key| {
                pass.call(manager, eu4_harmony_core_native::objects::GuiManager::CREATE_WINDOW, &[manager, key])
            })?;
            if picker == 0 {
                return Err("missing leader window".into());
            }
            let gui = picker + GuiWindow::GUI;
            game_string::with_string(m, b"unit_view", |key| pass.set(gui, 0x118, &[gui, key]))?;
            STATE.with_borrow_mut(|s| s.leaders_window = picker);
        }
        pass.window(picker, true)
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
