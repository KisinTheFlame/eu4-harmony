//! The refresh selects a name level, resolves the native option, renders
//! colors and handles timeline transitions. Its final two window updates
//! run separately when the GUI adopts the published mode.
use crate::drawing::{self, alerts, prepare, publication::PublicationRoot, SETTINGS, WORLD};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{application::idler, map_rva::REFRESH, Application, InGameIdler},
    points::Point,
};
use std::cell::Cell;

pub(super) const GUARDED: (u32, u32) = (0x8220cc, 0x8223a4);
const MODE_WINDOWS: usize = 0x822300;
const PANEL: usize = 0x2448;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x8220cc, "48 8b 86 30 03 00 00", "Select the map name level or resume the window updates", &MODE_NAMES).uses(&[idler::APPLICATION]),
        Point::keep(0x8220d3, "48 8b 88 60 03 00 00 45 33 c0 e8 fe 7a 88 00", "Make the names for the new map mode").uses(&[Application::MAP]),
        Point::mid_hook(MODE_WINDOWS, "48 8b 8e 48 24 00 00", "Leave the map mode windows to the GUI", &WINDOWS).uses(&[PANEL]),
        Point::keep(0x822307, "48 85 c9 74 07 8b d5 e8 4d 2e a2 00", "Update the map modes window"),
        Point::mid_hook(
            0x822330,
            "48 8b 05 41 db b1 01 44 38 80 83 74 00 00 0f 44 ca",
            "Select the map shortcut list from the published tutorial flag",
            &SHORTCUTS,
        )
        .uses(&[WORLD, alerts::TUTORIAL]),
        Point::keep(0x822341, "48 03 0d a0 9a c0 01", "Map shortcut lists in the settings").uses(&[SETTINGS]),
        Point::keep(0x8223a4, "4c 8d 9c 24 a0 00 00 00", "Return after the map mode change"),
        Point::keep(0x6ec4dc, "89 4f 40 48 8d 5f 40", "Store the resolved map mode option").uses(&[prepare::IDLER_MAP_MODE_ARG]),
    ]
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::drawing) struct PanelMode {
    mode: u32,
    option: u32,
    tutorial: bool,
}

thread_local! {
    static ADOPTING: Cell<Option<PanelMode>> = const { Cell::new(None) };
    static LAST: Cell<Option<(PublicationRoot, usize, usize, PanelMode)>> = const { Cell::new(None) };
}

pub(super) fn adopting() -> bool {
    ADOPTING.get().is_some()
}

impl PanelMode {
    pub(in crate::drawing) fn read(m: &Memory, idler: usize) -> Result<Self> {
        Ok(Self {
            mode: m.u32(idler + InGameIdler::MODE)?,
            option: m.u32(idler + prepare::IDLER_MAP_MODE_ARG)?,
            tutorial: m.u8(m.ptr(m.at(WORLD))? + alerts::TUTORIAL)? != 0,
        })
    }

    pub(in crate::drawing) fn adopt(self, m: &Memory, idler: usize) -> Result<()> {
        let root = drawing::panels::ordered_root().ok_or("expired map viewer")?;
        let panel = m.ptr(idler + PANEL)?;
        let minimap = m.ptr(idler + InGameIdler::MINIMAP)?;
        if LAST.get().is_some_and(|(r, p, w, prior)| r.same_context(&root) && p == panel && w == minimap && prior == self) {
            return Ok(());
        }
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                ADOPTING.set(None);
            }
        }
        let _restore = Restore;
        ADOPTING.set(Some(self));
        REFRESH.call(m, [idler, self.mode as usize, 0, 0])?;
        LAST.set(Some((root, panel, minimap, self)));
        drawing::staged::bump_gui_reuse_epoch();
        Ok(())
    }
}

pub(in crate::drawing) fn apply_map_mode(m: &Memory, idler: usize, mode: u32, arg: u8, force: u8) -> Result<()> {
    // The special timeline transition also hides/restores windows. Keep
    // those native calls under the same presentation guard as selection.
    if !drawing::producing_layers() || !drawing::sim_holds() {
        return Err("map mode change outside simulation preparation".into());
    }
    REFRESH.call(m, [idler, mode as usize, arg as usize, force as usize])?;
    Ok(())
}

mid_hook! {
    MODE_NAMES(ctx) -> Names = 0x8220d3, Windows = MODE_WINDOWS => {
        if adopting() {
            return Exit::Windows;
        }
        ctx.rax = unsafe { *((ctx.rsi + idler::APPLICATION) as *const usize) };
        Exit::Names
    }
}

mid_hook! {
    WINDOWS(ctx) -> Panel = 0x822307, Done = 0x8223a4 => {
        if drawing::producing_layers() { return Exit::Done }
        ctx.rcx = unsafe { *((ctx.rsi + PANEL) as *const usize) };
        Exit::Panel
    }
}

mid_hook! {
    SHORTCUTS(ctx) -> Settings = 0x822341 => {
        let tutorial = if let Some(mode) = ADOPTING.get() {
            mode.tutorial
        } else {
            let m = eu4_harmony_core_native::hooked_memory();
            ctx.rax = unsafe { *(m.at(WORLD) as *const usize) };
            unsafe { *((ctx.rax + alerts::TUTORIAL) as *const u8) != 0 }
        };
        if !tutorial { ctx.rcx = ctx.rdx; }
        Exit::Settings
    }
}
