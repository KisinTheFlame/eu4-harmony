//! Simulation prepares names, colors and terrain. The GUI applies timeline
//! transitions between displayed modes and updates the map mode controls.
use crate::drawing::{self, alerts, prepare, publication::PublicationRoot, SETTINGS, WORLD};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{application::idler, map_rva::REFRESH, Application, InGameIdler},
    points::Point,
};
use std::cell::Cell;

pub(super) const GUARDED: (u32, u32) = (0x82205c, 0x8223a4);
const TIMELINE: u32 = 0x25;
const MODE_WINDOWS: usize = 0x822300;
const PANEL: usize = 0x2448;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x82205c, "8b 5e 2c 8d 45 fe", "Select the map mode or adopt a published panel mode", &ADOPT_ENTRY).uses(&[InGameIdler::MODE]),
        Point::keep(0x822062, "83 f8 41 77 60", "Branch on map mode range for label level"),
        Point::keep(0x8220cc, "48 8b 86 30 03 00 00", "The application for the map name level").uses(&[idler::APPLICATION]),
        Point::keep(0x8220d3, "48 8b 88 60 03 00 00 45 33 c0 e8 fe 7a 88 00", "Make the names for the new map mode").uses(&[Application::MAP]),
        Point::mid_hook(0x8220f4, "83 fd 25 0f 85 e9 00 00 00", "Skip timeline window updates during simulation map preparation", &TIMELINE_WINDOWS),
        Point::keep(0x8220fd, "48 8b 86 d8 12 00 00", "Hide interface windows when entering timeline mode"),
        Point::keep(0x8221e6, "83 fb 25 0f 85 e1 00 00 00", "Restore interface windows when leaving timeline mode"),
        Point::mid_hook(0x8222d0, "83 7e 30 00 75 06", "Skip terrain layer state mutation when adopting map mode on the GUI thread", &TERRAIN_TRANSITION)
            .uses(&[InGameIdler::PREVIOUS_MODE]),
        Point::keep(0x8222d6, "85 ed 75 06 eb 24 85 ed 75 20", "Update terrain mode flag on map transition"),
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
    pub(in crate::drawing) mode: u32,
    option: u32,
    tutorial: bool,
}

thread_local! {
    static ADOPTING: Cell<Option<(PanelMode, u32)>> = const { Cell::new(None) };
    static LAST: Cell<Option<(PublicationRoot, usize, usize, PanelMode)>> = const { Cell::new(None) };
}

pub(super) fn adopting() -> bool {
    ADOPTING.get().is_some()
}

pub fn displayed_map_mode(m: &Memory, idler: usize) -> Result<u32> {
    if drawing::on_main() && drawing::panels::uses_ordered_inputs() {
        if let Some(root) = drawing::panels::ordered_root() {
            if let Some((_, _, _, prior)) = LAST.get().filter(|(r, ..)| r.same_context(&root)) {
                return Ok(prior.mode);
            }
        }
        return Ok(drawing::snapshot::WorldSnapshot::published_layers(idler).map_or(1, |layers| layers.mode.mode));
    }
    m.u32(idler + InGameIdler::MODE)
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
        let prior_mode = if let Some((_, p, w, prior)) = LAST.get().filter(|(r, ..)| r.same_context(&root)) {
            if p == panel && w == minimap && prior == self {
                return Ok(());
            }
            prior.mode
        } else if self.mode == TIMELINE {
            1
        } else {
            self.mode
        };
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                ADOPTING.set(None);
            }
        }
        let _restore = Restore;
        ADOPTING.set(Some((self, prior_mode)));
        REFRESH.call(m, [idler, self.mode as usize, 0, 0])?;
        LAST.set(Some((root, panel, minimap, self)));
        drawing::staged::bump_gui_reuse_epoch();
        Ok(())
    }
}

pub(in crate::drawing) fn apply_map_mode(m: &Memory, idler: usize, mode: u32, arg: u8, force: u8) -> Result<()> {
    if !drawing::producing_layers() {
        return Err("map mode change outside simulation preparation".into());
    }
    REFRESH.call(m, [idler, mode as usize, arg as usize, force as usize])?;
    Ok(())
}

mid_hook! {
    ADOPT_ENTRY(ctx) -> Native = 0x822062, Timeline = 0x8220f4, Windows = MODE_WINDOWS => {
        if let Some((mode, prior)) = ADOPTING.get() {
            if (mode.mode == TIMELINE) != (prior == TIMELINE) {
                ctx.rbx = prior as usize;
                return Exit::Timeline;
            }
            return Exit::Windows;
        }
        ctx.rbx = unsafe { *((ctx.rsi + InGameIdler::MODE) as *const u32) } as usize;
        ctx.rax = ctx.ebp().wrapping_sub(2) as usize;
        Exit::Native
    }
}

mid_hook! {
    TIMELINE_WINDOWS(ctx) -> Enter = 0x8220fd, LeaveCheck = 0x8221e6, Terrain = 0x8222d0 => {
        if drawing::producing_layers() { return Exit::Terrain; }
        if ctx.ebp() == TIMELINE { Exit::Enter } else { Exit::LeaveCheck }
    }
}

mid_hook! {
    TERRAIN_TRANSITION(ctx) -> PrevZero = 0x8222d6, PrevNonZero = 0x8222dc, Windows = MODE_WINDOWS => {
        if adopting() { return Exit::Windows; }
        let prev = unsafe { *((ctx.rsi + InGameIdler::PREVIOUS_MODE) as *const u32) };
        if prev != 0 { Exit::PrevNonZero } else { Exit::PrevZero }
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
        let tutorial = if let Some((mode, _)) = ADOPTING.get() {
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
