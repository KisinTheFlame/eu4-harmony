//! World-derived map passes run during simulation publication. Outside an
//! ordered session, main-thread preparation retains the native order.
//! The camera suffix and ambient sound always follow presentation.
use super::{colors, staged, weather, APP, PDX_MAP, SETTINGS};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{campaign::globals::WORLD, World};
use eu4_harmony_core_native::objects::{Application, Camera, GraphicalMap, InGameIdler};
use eu4_harmony_core_native::points::{GameFunction, Point};
use std::sync::atomic::{AtomicU64, Ordering};
mod sound;

const PDXMAP_PASSES: GameFunction<8> = GameFunction::at(0x12dab90);
const MAP_SHADOW: usize = 0x60;
const WEATHER_FADE: usize = 0x104;
static ISSUED_WEATHER_FADE_GEN: AtomicU64 = AtomicU64::new(0);
static APPLIED_WEATHER_FADE_GEN: AtomicU64 = AtomicU64::new(0);
static COMPLETED_WEATHER_FADE_GEN: AtomicU64 = AtomicU64::new(0);

pub(super) fn reset_weather_fade() {
    ISSUED_WEATHER_FADE_GEN.store(0, Ordering::Release);
    APPLIED_WEATHER_FADE_GEN.store(0, Ordering::Release);
    COMPLETED_WEATHER_FADE_GEN.store(0, Ordering::Release);
}

pub(super) fn issued_weather_fade_gen() -> u64 {
    ISSUED_WEATHER_FADE_GEN.load(Ordering::Acquire)
}

// Start the transition only once the corresponding pixels have been submitted.
pub(super) fn apply_weather_fade(m: &Memory, generation: u64) -> Result<()> {
    if generation > APPLIED_WEATHER_FADE_GEN.load(Ordering::Acquire) {
        let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
        m.write(map + WEATHER_FADE, &0f32.to_le_bytes())?;
        APPLIED_WEATHER_FADE_GEN.store(generation, Ordering::Release);
    }
    Ok(())
}

pub(super) const CLEAR_LISTS: GameFunction<0> = GameFunction::at(0x10a69e0);
pub(super) use sound::ambient;

pub(super) fn rebuilding_passes() -> bool {
    weather::preparing()
}

pub(super) fn points() -> Vec<Point> {
    let mut points = sound::points();
    points.extend([
        Point::keep(0x814ebe, "41 8b 85 88 03 00 00 85 c0 0f 84 a9 00 00 00 a8 40", "Pending map refresh flags").uses(&[InGameIdler::REFRESH_MASK]),
        Point::keep(0x814ef4, "41 c6 45 50 01", "Set the map refresh flag").uses(&[InGameIdler::REFRESH_FLAG]),
        Point::keep(0x814f61, "41 89 b5 88 03 00 00 49 8b 85 90 03 00 00 49 89 85 98 03 00 00", "Clear pending map changes").uses(&[
            InGameIdler::REFRESH_MASK,
            InGameIdler::REFRESH_LIST,
            InGameIdler::REFRESH_LIST + 8,
        ]),
        Point::keep(
            0x8143b6,
            "80 bd 3a 03 00 00 00 75 31 41 80 bd 3b 03 00 00 01 75 27 41 c6 85 3b 03 00 00 00",
            "Redraw the minimap after rebuilding the province layer",
        )
        .uses(&[IDLER_PASSES + 2, IDLER_PASSES + 3]),
        Point::keep(PDXMAP_PASSES, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "Rebuild selected map layers"),
        Point::keep(
            0x10a5213,
            "48 8b 05 5e ac 29 01 80 b8 10 1e 00 00 00 75 16 f3 0f 10 83 04 01 00 00",
            "Wait for daily updates and the current weather transition",
        )
        .uses(&[WORLD, World::DAILY_UPDATE, WEATHER_FADE]),
        Point::keep(0x10a523c, "48 8b 43 60", "Shadow layer for map passes").uses(&[MAP_SHADOW]),
        Point::keep(0x10a5b4b, "c7 83 04 01 00 00 00 00 80 3f", "Complete the weather transition").uses(&[WEATHER_FADE]),
        Point::mid_hook(
            0x10a5b55,
            "80 bb a0 25 00 00 00 8b 83 40 06 00 00 89 83 fc 00 00 00 74 1c",
            "copy name fade and test for a pending rebuild",
            &NAMES_DUE_HOOK,
        )
        .uses(&[GraphicalMap::NAMES_DUE, FADE, FRAME_FADE]),
        Point::keep(0x10a5b6a, "45 33 c0", "begin a name rebuild"),
        Point::keep(NAMES_MADE, "c7 83 38 06 00 00 0f 00 00 00", "reset the map name level before rebuilding").uses(&[MAP_NAMES_LEVEL]),
        Point::keep(NAMES_GO_ON, "48 8b cb e8 61 40 00 00 c6 83 a0 25 00 00 00", "the map's names call in the drawing").uses(&[GraphicalMap::NAMES_DUE]),
        Point::keep(NAMES_SKIP, "4c 8b 4b 60 4d 8b c5", "after the map's names in the drawing"),
        // cmp byte ptr [r15 + 0x34], 0; jne; cmp byte ptr [r15 + 0x44], 0; je
        Point::keep(0x818619, "41 80 7f 34 00 75 07 41 80 7f 44 00 74 3a", "the map mode's colors' flags").uses(&[IDLER_COLORS_DUE, IDLER_COLORS_ASKED]),
        Point::keep(CLOCK, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9", "the colors' clock"),
        // lea rax, [r15 + 0x33d]; lea r10, [r15 + 0x33c]; lea r11, [r15 + 0x33a];
        // lea r9, [r15 + 0x339]; lea r8, [r15 + 0x338]: the passes' bytes.
        Point::mid_hook(
            PASSES_ASKED,
            "49 8d 87 3d 03 00 00 4d 8d 97 3c 03 00 00 4d 8d 9f 3a 03 00 00 4d 8d 8f 39 03 00 00 4d 8d 87 38 03 00 00",
            "the off-screen passes' bytes, in the drawing",
            &PASSES_ASKED_HOOK,
        )
        .uses(&[IDLER_PASSES, IDLER_PASSES + 1, IDLER_PASSES + 2, IDLER_PASSES + 4, IDLER_PASSES + 5]),
        // mov [rsp + 0x30], rax; mov [rsp + 0x28], r10; mov [rsp + 0x20], r11;
        // mov rdx, [r15 + 0x1200]; call PASSES
        Point::keep(PASSES_ASKED_GO_ON, "48 89 44 24 30 4c 89 54 24 28 4c 89 5c 24 20 49 8b 97 00 12 00 00 e8 26 c9 88 00", "the off-screen passes called")
            .uses(&[InGameIdler::CAMERA]),
        Point::keep(PASSES, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 57 41 54", "the off-screen passes"),
        Point::mid_hook_after_call(PASSES_SUFFIX, "48 8b 3d c4 11 15 01", "the off-screen passes' camera suffix", &PASSES_SUFFIX_HOOK).uses(&[SETTINGS]),
        Point::keep(PASSES_SUFFIX_GO_ON, "80 bf 3b 01 00 00 00", "the off-screen passes' camera suffix goes on"),
        Point::keep(PASSES_SUFFIX_EPILOGUE, "48 8b 5c 24 30 48 8b 74 24 38 48 83 c4 20 5f c3", "the off-screen passes' epilogue"),
        // Camera main view passed to entity system update (0x81586a):
        // mov rcx, [r13 + 0x1200]; lea rax, [rcx + 0x30]
        Point::keep(0x81586a, "49 8b 8d 00 12 00 00 48 8d 41 30", "the camera's main view for 3D mesh submission")
            .uses(&[InGameIdler::CAMERA, Camera::MAIN_VIEW]),
        Point::keep(0x1540200, "48 89 42 08", "a mesh draw item's mesh pointer").uses(&[MESH_DRAW_ITEM_MESH]),
        Point::keep(0x1540224, "49 83 41 08 50", "a mesh draw item's stride").uses(&[MESH_DRAW_ITEM_SIZE]),
        Point::keep(
            CLEAR_LISTS,
            "48 8b 05 59 1e 2b 01 48 8b 0d 52 15 2c 01 48 89 05 53 1e 2b 01 48 8b 05 d4 1e 2b 01 48 89 05 d5 1e 2b 01",
            "3D mesh opaque and transparent render lists (view 0)",
        )
        .uses(&[MESH_OPAQUE_LISTS, MESH_TRANSPARENT_LISTS]),
        Point::keep(
            0x10a6a11,
            "48 8b 05 40 1e 2b 01 48 89 05 41 1e 2b 01 48 8b 05 c2 1e 2b 01 48 89 05 c3 1e 2b 01",
            "3D mesh opaque and transparent render lists (view 1)",
        )
        .uses(&[MESH_OPAQUE_LISTS + MESH_VIEW_STRIDE, MESH_TRANSPARENT_LISTS + MESH_VIEW_STRIDE]),
        Point::keep(
            0x10a6a3b,
            "48 8b 05 2e 1e 2b 01 48 89 05 2f 1e 2b 01 48 8b 05 b0 1e 2b 01 48 89 05 b1 1e 2b 01",
            "3D mesh opaque and transparent render lists (view 2)",
        )
        .uses(&[MESH_OPAQUE_LISTS + 2 * MESH_VIEW_STRIDE, MESH_TRANSPARENT_LISTS + 2 * MESH_VIEW_STRIDE]),
    ]);
    points
}

/// The graphical map's names' level, which the names are made for.
pub(super) const MAP_NAMES_LEVEL: usize = 0x638;
/// The map's names made again (rcx the graphical map, edx the level, r8b
/// whether even for the level they have): from the countries and the
/// provinces, their meshes through the back end. The 3D map's drawing does
/// it when they are due: the level set to 15, which none is, the names made
/// for the level they had, and the flag cleared (`0x10a5b55`–`0x10a5b7f`).
const MAKE_NAMES: GameFunction<3> = eu4_harmony_core_native::objects::campaign::functions::MAKE_NAMES;
const NAMES_MADE: usize = 0x10a5b6d;
const NAMES_GO_ON: usize = 0x10a5b77;
const NAMES_SKIP: usize = 0x10a5b86;

const FADE: usize = 0x640;
const FRAME_FADE: usize = 0xfc;

mid_hook! {
    NAMES_DUE_HOOK(ctx) -> Rebuild = 0x10a5b6a, Skip = NAMES_SKIP => {
        // The camera animates this value on every draw, including GUI frames.
        let fade = unsafe { *((ctx.rbx + FADE) as *const u32) };
        ctx.rax = fade as usize;
        unsafe { *((ctx.rbx + FRAME_FADE) as *mut u32) = fade };
        if staged::completed(Completed::Names) {
            if unsafe { *((ctx.rbx + WEATHER_FADE) as *const f32) } >= 1.0 {
                COMPLETED_WEATHER_FADE_GEN.store(APPLIED_WEATHER_FADE_GEN.load(Ordering::Acquire), Ordering::Release);
            }
            return Exit::Skip;
        }
        if unsafe { *((ctx.rbx + GraphicalMap::NAMES_DUE) as *const u8) } == 0 {
            Exit::Skip
        } else {
            Exit::Rebuild
        }
    }
}

/// The map mode's colors: the graphical map, the map mode, a second value.
const COLORS: GameFunction<3> = GameFunction::at(eu4_harmony_core_native::objects::map_rva::RENDERER);
/// The clock the colors' refresh is timed by: writes the time at its
/// argument and returns it.
const CLOCK: GameFunction<1> = GameFunction::at(0x5bf840);
/// The in-game idler's fields the first steps read.
pub(super) const IDLER_COLORS_DUE: usize = 0x34;
const IDLER_COLORS_ASKED: usize = 0x44;
pub(super) const IDLER_COLORS_AT: usize = 0x38;
pub(super) const IDLER_MAP_MODE_ARG: usize = 0x40;
/// The off-screen passes (`0x10a51e0`: the graphical map, the camera, and
/// pointers to five of the idler's bytes from `+0x338`: `+0x338`, `+0x339`,
/// `+0x33a`, `+0x33c`, `+0x33d`), which the drawing calls before its scene:
/// the rebuilds the bytes ask for (the provinces' texture made again from the
/// list of provinces at `[world + 0x1e00] + 0x340`, the trees, `0x13bd3a0`),
/// the bytes cleared after (`+0x339` only once the map's fade `+0x104` is
/// whole), the names set due when a rebuild ran; then what follows the
/// camera, whatever the bytes. The day asks for the rebuild (`0x9f5ee7`) and
/// appends to that list (`0x9f7a12`), with no crossing: run by the drawing
/// thread, the rebuild emptied a vector the day was appending to, and read
/// the provinces as the day changed them (docs/game/interface/map-drawing-reads.md).
/// The world owner runs the passes during preparation, and the
/// drawing thread's call (`0x81887c`–`0x8188b5`) is given five bytes of the
/// framework's, never set, so that it asks for no rebuild.
const PASSES: GameFunction<7> = GameFunction::at(0x10a51e0);
const PASSES_ASKED: usize = 0x81887c;
const PASSES_ASKED_GO_ON: usize = 0x81889f;
/// Inside `0x12dab90`, after the flagged rebuilds (`0x12efe40`, trees,
/// `0x13bd3a0`) and right where the camera-dependent suffix (`0x12e8c00`,
/// `0x12e5d30`, `0x12dac90`) begins: `mov rdi, [SETTINGS]`. Main-thread
/// preparation skips this suffix (jumping to the common epilogue `0x12dac7a`)
/// so the drawing thread runs it once with its live camera and without
/// colliding with Direct3D 9's device lock during `Present`
/// (docs/game/interface/drawing-boundaries.md).
const PASSES_SUFFIX: usize = 0x12dac1d;
const PASSES_SUFFIX_GO_ON: usize = 0x12dac24;
const PASSES_SUFFIX_EPILOGUE: usize = 0x12dac7a;
pub(in crate::drawing) const IDLER_PASSES: usize = 0x338;

mid_hook! {
    PASSES_SUFFIX_HOOK(ctx) -> GoesOn = PASSES_SUFFIX_GO_ON, Epilogue = PASSES_SUFFIX_EPILOGUE => {
        if rebuilding_passes() {
            return Exit::Epilogue;
        }
        ctx.rdi = unsafe { *(eu4_harmony_core_native::hooked_memory().at(SETTINGS) as *const usize) };
        Exit::GoesOn
    }
}

/// The bytes the drawing thread's passes are given: never set, so no
/// rebuild is asked for; the passes write zeros into them as they clear them.
static mut NO_PASSES: [u8; 8] = [0; 8];

mid_hook! {
    PASSES_ASKED_HOOK(ctx) -> Done = PASSES_ASKED_GO_ON => {
        if staged::completed(Completed::Passes) {
            let base = (&raw mut NO_PASSES) as *mut u8 as usize;
            ctx.r8 = base;
            ctx.r9 = base + 1;
            ctx.r11 = base + 2;
            ctx.r10 = base + 3;
            ctx.rax = base + 4;
        } else {
            ctx.r8 = ctx.r15 + 0x338;
            ctx.r9 = ctx.r15 + 0x339;
            ctx.r11 = ctx.r15 + 0x33a;
            ctx.r10 = ctx.r15 + 0x33c;
            ctx.rax = ctx.r15 + 0x33d;
        }
        Exit::Done
    }
}

/// An inline recovery resumes after the last completed native step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Completed {
    #[default]
    None,
    Tooltips,
    Colors,
    Passes,
    Names,
}

/// For a prepared frame drawn concurrently with simulation, in the drawing's
/// order: the first steps, the off-screen passes' rebuilds and map names.
pub(super) fn frame(m: &Memory, idler: usize, done: &mut Completed) -> eu4_harmony_core_base::Result<()> {
    let staged_sim = super::on_sim() && super::panels::uses_ordered_inputs();
    if staged_sim {
        refresh_map(m, idler)?;
    }
    first_steps(m, idler)?;
    *done = Completed::Colors;
    passes(m, idler)?;
    if staged_sim {
        finish_minimap_refresh(m, idler)?;
    }
    *done = Completed::Passes;
    make_names(m)?;
    *done = Completed::Names;
    Ok(())
}

/// The drawing's first steps, as the drawing does them (`0x8185e7`–`0x81865c`).
fn first_steps(m: &Memory, idler: usize) -> eu4_harmony_core_base::Result<()> {
    if super::on_main() && !super::panels::uses_ordered_inputs() {
        ambient(m, idler)?;
    }
    if m.u8(idler + IDLER_COLORS_DUE)? != 0 || m.u8(idler + IDLER_COLORS_ASKED)? != 0 {
        let mut now = 0i64;
        let at = CLOCK.call(m, [&raw mut now as usize])?;
        let now = if at != 0 { m.u64(at)? as i64 } else { now };
        if now >= m.u64(idler + IDLER_COLORS_AT)? as i64 {
            let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
            let (mode, arg) = (m.u32(idler + InGameIdler::MODE)? as usize, m.u32(idler + IDLER_MAP_MODE_ARG)? as usize);
            colors::prepare(map, || COLORS.call(m, [map, mode, arg]))?;
            m.write(idler + IDLER_COLORS_DUE, &[0])?;
            m.write(idler + IDLER_COLORS_ASKED, &[0])?;
        }
    }
    Ok(())
}

/// The off-screen passes ([`PASSES`]) as the drawing calls them, with the
/// idler's own bytes: only the rebuilds they ask for are done here; when no
/// rebuild byte is set, `0x10a51e0` does nothing to flags or world-derived
/// state and is skipped, and when a rebuild runs, `PASSES_SUFFIX_HOOK` skips
/// the camera-dependent suffix (`0x12dac1d..0x12dac7a`) so the drawing thread
/// runs it once without colliding with `Present`.
fn passes(m: &Memory, idler: usize) -> eu4_harmony_core_base::Result<()> {
    let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
    let camera = m.ptr(idler + InGameIdler::CAMERA)?;
    if map == 0 || camera == 0 {
        return Ok(());
    }
    if super::producing_layers() || (super::on_sim() && super::panels::uses_ordered_inputs()) {
        return rebuild_layers(m, idler, map, camera);
    }
    let mut asked = false;
    for i in [0usize, 1, 2, 4, 5] {
        if m.u8(idler + IDLER_PASSES + i)? != 0 {
            asked = true;
            break;
        }
    }
    if !asked {
        return Ok(());
    }
    let byte = |i: usize| idler + IDLER_PASSES + i;
    weather::prepare(m.ptr(map + PDX_MAP)?, || PASSES.call(m, [map, camera, byte(0), byte(1), byte(2), byte(4), byte(5)]))?;
    Ok(())
}

/// The map's names made again when they are due, as the 3D map's drawing
/// makes them.
fn make_names(m: &Memory) -> eu4_harmony_core_base::Result<()> {
    let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
    if map == 0 || m.u8(map + GraphicalMap::NAMES_DUE)? == 0 {
        return Ok(());
    }
    let level = m.u32(map + MAP_NAMES_LEVEL)?;
    super::glyphs::prepare(|| MAKE_NAMES.call(m, [map, level as usize, 1]))?;
    m.write(map + GraphicalMap::NAMES_DUE, &[0])?;
    Ok(())
}

pub(super) const MESH_OPAQUE_LISTS: usize = 0x2358840;
pub(super) const MESH_TRANSPARENT_LISTS: usize = 0x23588d0;
const MESH_VIEW_STRIDE: usize = 0x18;
pub(super) const MESH_VIEW_COUNT: usize = 3;
pub(super) const MESH_DRAW_ITEM_MESH: usize = 0x08;
pub(super) const MESH_DRAW_ITEM_SIZE: usize = 0x50;

fn refresh_map(m: &Memory, idler: usize) -> Result<()> {
    let mask = m.u32(idler + InGameIdler::REFRESH_MASK)?;
    let flags = idler + IDLER_PASSES;
    if mask != 0 {
        if mask & 0x40 != 0 {
            super::sim_loop::selection::schedule_current_map_colors(m, idler)?;
        }
        if mask & 1 != 0 {
            m.write(idler + InGameIdler::REFRESH_FLAG, &[1])?;
        }
        for (bit, offset) in [(2, 0), (8, 4), (0x10, 1), (0x80, 5)] {
            if mask & bit != 0 {
                m.write(flags + offset, &[1])?;
            }
        }
        if mask & 4 != 0 {
            m.write(flags + 2, &[1, 1])?;
        }
        m.write(idler + InGameIdler::REFRESH_MASK, &0u32.to_le_bytes())?;
        let list = idler + InGameIdler::REFRESH_LIST;
        m.write(list + 8, &m.ptr(list)?.to_le_bytes())?;
    }
    finish_minimap_refresh(m, idler)
}

fn finish_minimap_refresh(m: &Memory, idler: usize) -> Result<()> {
    let flags = idler + IDLER_PASSES;
    if m.u8(flags + 2)? == 0 && m.u8(flags + 3)? == 1 {
        m.write(flags + 3, &[0])?;
        super::minimap::redraw_on_sim(m, 0)?;
    }
    Ok(())
}

fn rebuild_layers(m: &Memory, idler: usize, map: usize, camera: usize) -> Result<()> {
    let layers = m.ptr(map + PDX_MAP)?;
    if layers == 0 {
        return Ok(());
    }
    let flags = idler + IDLER_PASSES;
    let colors = m.u8(flags)?;
    let pending = m.u8(flags + 1)?;
    let provinces = m.u8(flags + 2)?;
    let trees = m.u8(flags + 4)?;
    let straits = m.u8(flags + 5)?;
    let world = m.ptr(m.at(WORLD))?;
    let daily = world != 0 && m.u8(world + World::DAILY_UPDATE)? != 0;
    let done = COMPLETED_WEATHER_FADE_GEN.load(Ordering::Acquire) == issued_weather_fade_gen();
    let weather_due = pending != 0 && !daily && done;
    weather::prepare(layers, || {
        PDXMAP_PASSES.call(
            m,
            [layers, camera, colors as usize, usize::from(weather_due), provinces as usize, trees as usize, straits as usize, m.ptr(map + MAP_SHADOW)?],
        )
    })?;
    if colors != 0 || weather_due || provinces != 0 {
        if provinces != 0 {
            m.write(map + GraphicalMap::NAMES_DUE, &[1])?;
        }
        if weather_due {
            ISSUED_WEATHER_FADE_GEN.fetch_add(1, Ordering::AcqRel);
            m.write(flags + 1, &[0])?;
        }
        m.write(flags, &[0])?;
        m.write(flags + 2, &[0])?;
    }
    m.write(flags + 4, &[0, 0])
}
