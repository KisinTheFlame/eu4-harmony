//! Both providers return a tooltip in caller-owned storage. The unit view
//! dispatches to the card and single panel before the latter's own provider.
use super::*;
use eu4_harmony_core_native::{
    mid_hook,
    objects::{campaign::classes, ArmyPanel, UnitView},
    replace_hook,
};

const SELECTION_VIEW: usize = 0x5ba0;
const BATTLE_VIEW: usize = 0x11b0;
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

pub(super) fn points() -> Vec<Point> {
    vec![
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
impl Windows {
    pub fn order(m: &Memory, idler: usize) -> Result<Box<[ViewBinding]>> {
        use eu4_harmony_core_native::{containers, objects::InGameIdler};
        use eu4_harmony_core_world::domain::units::MAX_SELECTED;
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
        let ptr = |base: usize, offset: usize| if base == 0 { Ok(0) } else { m.ptr(base + offset) };
        let visible = |owner, offset| -> Result<usize> {
            let root = ptr(owner, offset)?;
            Ok(if root != 0 && m.u8(root + GuiWindow::DEAD)? == 0 && (!only_visible || panels::displayed_open(root, m.u8(root + GuiWindow::OPEN)? != 0)) {
                root
            } else {
                0
            })
        };
        let owner = |offset, class: usize| ptr(idler, offset).ok().filter(|&p| p != 0 && m.ptr(p) == Ok(m.at(class))).unwrap_or(0);
        let view = owner(SELECTION_VIEW, classes::UNIT_VIEW);
        let combat_view = owner(BATTLE_VIEW, COMBAT_CLASS);
        let combat = visible(combat_view, 0x28)?;
        Ok(Self {
            reorg: visible(ptr(view, 0x10)?, 0)?,
            bar: visible(view, UnitView::SELECTION_BAR)?,
            single: visible(ptr(view, 0x18)?, ArmyPanel::WINDOW)?,
            leaders: visible(ptr(view, COMMANDERS)?, 8)?,
            combat,
            binding: if combat == 0 { None } else { ViewBinding::from_binding(ptr(combat_view, 0x30)?) },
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
