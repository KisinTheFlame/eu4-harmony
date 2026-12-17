//! What the OS main thread prepares before handing the world back to the
//! simulation thread. This includes the parts of the game's drawing
//! (and post-draw work) that read the world, draw into an interface texture, or
//! prepare live GUI lists so subsequent prepared and L1 draws never read
//! mutable world state concurrently with `CWorld::DailyUpdate`.
//!
//! - [`scene`], before tooltips when staging a prepared frame: rebuilds
//!   the first GUI scene's prepared draw, cursor-hit, and owner lists from the
//!   live scene tree (`0x14dd010`'s CPU pass), after `0x14e9fa0` and deferred
//!   calls may have freed GUI elements whose embedded scene nodes (such as
//!   `CScrollbar+0x528`) bypass `0x14db6a0`.
//! - [`tooltips`], after the scene lists are fresh: updates tooltips
//!   ([`super::tooltip`]) so prepared/L1 frames skip the post-draw `0x6eb6e0`
//!   call (inline/paused frames run `0x6eb6e0` after `0xe1ac80` natively).
//! - [`frame`], for a prepared frame, in the drawing's order: its two first
//!   steps (docs/game/interface/frame-lifecycle.md, "The drawing's first
//!   steps"), the off-screen passes' rebuilds, the map's names when due
//!   (docs/game/interface/map-drawing-reads.md). Prepared/L1 draws then skip
//!   the first steps, skip map-name rebuilds, and run off-screen passes with no
//!   rebuilds requested.
use super::{colors, direct1, direct3, staged, weather, APP, IDLER_MAP, PDX_MAP, SETTINGS};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Application, Camera, GraphicalMap, InGameIdler};
use eu4_harmony_core_native::points::{GameFunction, Point};

pub(super) fn rebuilding_passes() -> bool {
    weather::preparing()
}

pub(super) fn points() -> Vec<Point> {
    vec![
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
        // comiss xmm0, [floor]: the ambient sound's floor of the master volume.
        Point::keep(0x8185f6, "0f 2f 05 db 93 5a 01", "the ambient sound's volume floor").uses(&[VOLUME_FLOOR]),
        Point::keep(AMBIENT, "48 8b c4 4c 89 40 18 48 89 50 10 48 89 48 08 55 53 56 57", "the ambient sound"),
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
            0x10a69e0,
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
    ]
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
        // The camera animates this value on every draw, including L1.
        let fade = unsafe { *((ctx.rbx + FADE) as *const u32) };
        ctx.rax = fade as usize;
        unsafe { *((ctx.rbx + FRAME_FADE) as *mut u32) = fade };
        if staged::completed(Completed::Names) || unsafe { *((ctx.rbx + GraphicalMap::NAMES_DUE) as *const u8) } == 0 {
            Exit::Skip
        } else {
            Exit::Rebuild
        }
    }
}

/// The settings' master volume, and the floor above which the ambient sound
/// is worked out.
const MASTER_VOLUME: usize = 0xb4;
const VOLUME_FLOOR: usize = 0x1dc19d8;
/// The ambient sound: the idler's sound object, the graphical map, the camera.
const AMBIENT: GameFunction<3> = GameFunction::at(0x6e7a50);
/// The map mode's colors: the graphical map, the map mode, a second value.
const COLORS: GameFunction<3> = GameFunction::at(eu4_harmony_core_native::objects::map_rva::RENDERER);
/// The clock the colors' refresh is timed by: writes the time at its
/// argument and returns it.
const CLOCK: GameFunction<1> = GameFunction::at(0x5bf840);
/// The in-game idler's fields the first steps read.
const IDLER_SOUND: usize = 0x5a0;
const IDLER_COLORS_DUE: usize = 0x34;
const IDLER_COLORS_ASKED: usize = 0x44;
const IDLER_COLORS_AT: usize = 0x38;
const IDLER_MAP_MODE: usize = 0x2c;
const IDLER_MAP_MODE_ARG: usize = 0x40;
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
/// The main thread runs the passes at the frame's preparation instead, and the
/// drawing thread's call (`0x81887c`–`0x8188b5`) is given five bytes of the
/// framework's, never set, so that it asks for no rebuild.
const PASSES: usize = 0x10a51e0;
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
const IDLER_PASSES: usize = 0x338;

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
    first_steps(m, idler)?;
    *done = Completed::Colors;
    passes(m, idler)?;
    *done = Completed::Passes;
    make_names(m)?;
    *done = Completed::Names;
    Ok(())
}

/// The drawing's first steps, as the drawing does them (`0x8185e7`–`0x81865c`).
fn first_steps(m: &Memory, idler: usize) -> eu4_harmony_core_base::Result<()> {
    let settings = m.ptr(m.at(SETTINGS))?;
    let volume = f32::from_bits(m.u32(settings + MASTER_VOLUME)?);
    let floor = f32::from_bits(m.u32(m.at(VOLUME_FLOOR))?);
    if volume > floor {
        let (map, camera) = (m.ptr(idler + IDLER_MAP)?, m.ptr(idler + InGameIdler::CAMERA)?);
        unsafe { direct3(m, AMBIENT)(idler + IDLER_SOUND, map, camera) };
    }
    if m.u8(idler + IDLER_COLORS_DUE)? != 0 || m.u8(idler + IDLER_COLORS_ASKED)? != 0 {
        let mut now = 0i64;
        let at = unsafe { direct1(m, CLOCK)(&mut now as *mut i64 as usize) };
        let now = if at != 0 { m.u64(at)? as i64 } else { now };
        if now >= m.u64(idler + IDLER_COLORS_AT)? as i64 {
            let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
            let (mode, arg) = (m.u32(idler + IDLER_MAP_MODE)? as usize, m.u32(idler + IDLER_MAP_MODE_ARG)? as usize);
            colors::prepare(map, || unsafe { direct3(m, COLORS)(map, mode, arg) });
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
    let byte = |i: usize| (idler + IDLER_PASSES + i) as *mut u8;
    type Passes = unsafe extern "C" fn(usize, usize, *mut u8, *mut u8, *mut u8, *mut u8, *mut u8);
    let run: Passes = unsafe { std::mem::transmute(m.at(PASSES)) };
    weather::prepare(m.ptr(map + PDX_MAP)?, || unsafe { run(map, camera, byte(0), byte(1), byte(2), byte(4), byte(5)) });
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
    m.write(map + MAP_NAMES_LEVEL, &15u32.to_le_bytes())?;
    super::glyphs::prepare(|| unsafe { direct3(m, MAKE_NAMES)(map, level as usize, 0) });
    m.write(map + GraphicalMap::NAMES_DUE, &[0])?;
    Ok(())
}

pub(super) const MESH_OPAQUE_LISTS: usize = 0x2358840;
pub(super) const MESH_TRANSPARENT_LISTS: usize = 0x23588d0;
const MESH_VIEW_STRIDE: usize = 0x18;
pub(super) const MESH_VIEW_COUNT: usize = 3;
pub(super) const MESH_DRAW_ITEM_MESH: usize = 0x08;
pub(super) const MESH_DRAW_ITEM_SIZE: usize = 0x50;
