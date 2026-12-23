//! The grid, terrain, rivers and water use a handful of CMap fields.
//! Keep the game's floating point operations and sampler selection intact.
//! Both the CMap loads and the two shared display settings use their
//! original offsets in one projection. No live map or settings pointer
//! crosses the boundary.
use super::snapshot::MapLayersSnapshot;
use super::SETTINGS;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::campaign::globals::{MAP, WORLD};
use eu4_harmony_core_native::objects::{InGameIdler, World};
use eu4_harmony_core_native::points::Point;
use std::cell::RefCell;
use std::sync::Arc;

const RESETTING: usize = 0x1158;
const WIDTH: usize = 0x28;
const HEIGHT: usize = 0x2c;
pub(super) const SHOW_BORDERS: usize = 0x13a;
pub(super) const POLITICAL_TERRAIN: usize = 0x14a;
pub(super) const SHAPES: usize = 0x6c0;
pub(super) const SHAPE_SIZE: usize = 0x230;
pub(super) const BLEND: usize = 0x1b40;
const FIRST: usize = 0x1b44;
const SECOND: usize = 0x1b48;
const TERRAIN_SHADER: usize = 0xac;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct State {
    pub(super) mode: i32,
    pub(super) show_borders: bool,
    pub(super) political_terrain: bool,
    pub(super) blend: u32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) seasons: [i32; 2],
}

#[repr(C)]
pub(super) struct Inputs {
    mode: i32,
    reserved: [u8; WIDTH - 4],
    width: u32,
    height: u32,
    before_settings: [u8; SHOW_BORDERS - HEIGHT - 4],
    show_borders: u8,
    between_settings: [u8; POLITICAL_TERRAIN - SHOW_BORDERS - 1],
    political_terrain: u8,
    before_shapes: [u8; SHAPES - POLITICAL_TERRAIN - 1],
    zero: usize,
    shape_bytes: usize,
    before_seasons: [u8; BLEND - SHAPES - 16],
    blend: u32,
    seasons: [i32; 2],
}

const _: () = {
    assert!(std::mem::offset_of!(Inputs, width) == WIDTH);
    assert!(std::mem::offset_of!(Inputs, height) == HEIGHT);
    assert!(std::mem::offset_of!(Inputs, show_borders) == SHOW_BORDERS);
    assert!(std::mem::offset_of!(Inputs, political_terrain) == POLITICAL_TERRAIN);
    assert!(std::mem::offset_of!(Inputs, zero) == SHAPES);
    assert!(std::mem::offset_of!(Inputs, shape_bytes) == SHAPES + 8);
    assert!(std::mem::offset_of!(Inputs, blend) == BLEND);
    assert!(std::mem::offset_of!(Inputs, seasons) == FIRST);
    assert!(SECOND == FIRST + 4);
};

impl Default for Inputs {
    fn default() -> Self {
        Self {
            mode: 0,
            reserved: [0; WIDTH - 4],
            width: 0,
            height: 0,
            before_settings: [0; SHOW_BORDERS - HEIGHT - 4],
            show_borders: 0,
            between_settings: [0; POLITICAL_TERRAIN - SHOW_BORDERS - 1],
            political_terrain: 0,
            before_shapes: [0; SHAPES - POLITICAL_TERRAIN - 1],
            zero: 0,
            shape_bytes: 0,
            before_seasons: [0; BLEND - SHAPES - 16],
            blend: 0,
            seasons: [0; 2],
        }
    }
}

impl Inputs {
    pub(super) fn capture(&mut self, m: &Memory, idler: usize) -> Result<State> {
        let world = World::current(m)?.ok_or("missing map world")?;
        if world.map_manager(m)?.map(|v| v.addr()) != Some(idler) || m.u8(idler + RESETTING)? != 0 {
            return Err("map unavailable during interface change or reset".into());
        }
        self.mode = m.u32(idler + InGameIdler::MODE)? as i32;
        let settings = m.ptr(m.at(SETTINGS))?;
        self.show_borders = m.u8(settings + SHOW_BORDERS)?;
        self.political_terrain = m.u8(settings + POLITICAL_TERRAIN)?;
        let map = m.ptr(m.at(MAP))?;
        self.width = m.u32(map + WIDTH)?;
        self.height = m.u32(map + HEIGHT)?;
        let count = containers::span(m.ptr(map + SHAPES)?, m.ptr(map + SHAPES + 8)?, SHAPE_SIZE, u16::MAX as usize + 1)?;
        if count == 0 || self.width == 0 || self.height == 0 {
            return Err("empty map geometry".into());
        }
        self.shape_bytes = count * SHAPE_SIZE;
        self.blend = m.u32(map + BLEND)?;
        self.seasons = [m.u32(map + FIRST)? as i32, m.u32(map + SECOND)? as i32];
        Ok(self.state())
    }

    fn state(&self) -> State {
        State {
            mode: self.mode,
            show_borders: self.show_borders != 0,
            political_terrain: self.political_terrain != 0,
            blend: self.blend,
            width: self.width,
            height: self.height,
            seasons: self.seasons,
        }
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Arc<MapLayersSnapshot>>> = const { RefCell::new(None) };
}

pub(super) fn activate(frame: &Arc<MapLayersSnapshot>) -> impl Drop {
    struct Restore(Option<Arc<MapLayersSnapshot>>, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.replace(self.0.take());
        }
    }
    Restore(ACTIVE.replace(Some(frame.clone())), std::marker::PhantomData)
}

pub(super) fn current() -> Option<State> {
    ACTIVE.with_borrow(|frame| frame.as_ref().map(|f| f.map.state()))
}

fn native_global(rva: usize) -> usize {
    #[cfg(feature = "dev")]
    if rva == WORLD {
        super::display_test::world_access("map world fallback");
    }
    unsafe { *(eu4_harmony_core_native::hooked_memory().at(rva) as *const usize) }
}

fn values_or(global: usize) -> usize {
    ACTIVE.with_borrow(|frame| frame.as_ref().map_or_else(|| native_global(global), |f| std::ptr::from_ref(&f.map) as usize))
}

fn map_values() -> usize {
    values_or(MAP)
}

mid_hook! { GRID(ctx) -> Next = 0x12e5d67 => { ctx.r10 = map_values(); Exit::Next } }
mid_hook! { SEASONS(ctx) -> Next = 0x12e68f2 => { ctx.r14 = map_values(); Exit::Next } }
mid_hook! { TERRAIN(ctx) -> Next = 0x12e6c5c => { ctx.r8 = map_values(); Exit::Next } }
mid_hook! { RIVERS(ctx) -> Next = 0x12e0f50 => { ctx.rbx = map_values(); Exit::Next } }
mid_hook! { WATER(ctx) -> Next = 0x12e71ce => { ctx.rcx = map_values(); Exit::Next } }
mid_hook! { BORDER_GRID(ctx) -> Next = 0x12dd643 => { ctx.rax = map_values(); Exit::Next } }
mid_hook! { POLITICAL(ctx) -> Next = 0x12db119 => { ctx.rax = values_or(SETTINGS); Exit::Next } }
mid_hook! { BORDER_LISTS(ctx) -> Next = 0x12dd3bf => { ctx.rax = values_or(SETTINGS); Exit::Next } }
mid_hook! { BORDER_DRAW(ctx) -> Next = 0x12dddb7 => { ctx.rax = values_or(SETTINGS); Exit::Next } }

mid_hook! {
    READY(ctx) -> Native = 0x10a5ba6, Check = 0x10a5bb6 => {
        if current().is_some() {
            // Reset was excluded during capture.
            ctx.rax = 0;
            Exit::Check
        } else {
            ctx.rax = native_global(WORLD);
            Exit::Native
        }
    }
}

mid_hook! {
    MODE(ctx) -> Next = 0x12db0f5 => {
        ctx.rbx = ctx.rcx;
        unsafe { *(ctx.stack_addr(0x1d0) as *mut [u8; 16]) = ctx.xmm[6] };
        ctx.rsi = ctx.r8;
        ctx.rdi = ctx.rdx;
        if let Some(state) = current() {
            ctx.rcx = state.mode as u32 as usize;
        } else {
            ctx.rax = native_global(WORLD);
            ctx.r9 = unsafe { *((ctx.rax + World::MAP_MANAGER) as *const usize) };
            ctx.rcx = unsafe { *((ctx.r9 + InGameIdler::MODE) as *const u32) } as usize;
        }
        Exit::Next
    }
}

mid_hook! {
    SAMPLER(ctx) -> Native = 0x12e6ade, Special = 0x12e6af2, Ordinary = 0x12e6aad => {
        if let Some(state) = current() {
            ctx.r8 = unsafe { *((ctx.rdi + TERRAIN_SHADER) as *const u32) } as usize;
            if state.mode == 4 { Exit::Special } else { Exit::Ordinary }
        } else {
            ctx.rax = native_global(WORLD);
            Exit::Native
        }
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x78f300, "48 69 f1 30 02 00 00", "map shape stride").uses(&[SHAPE_SIZE]),
        Point::method(super::MAP_MANAGER, 0x140, 0x802540, "check whether the map is resetting"),
        Point::keep(0x802540, "0f b6 81 58 11 00 00 c3", "map drawing suspended during reset").uses(&[RESETTING]),
        Point::mid_hook_after_call(0x10a5b9f, "48 8b 05 d2 a2 29 01", "select the map reset check", &READY).uses(&[WORLD]),
        Point::keep(0x10a5ba6, "48 8b 88 00 1e 00 00 48 8b 01 ff 90 40 01 00 00", "query the active map manager").uses(&[World::MAP_MANAGER]),
        Point::keep(0x10a5bb6, "0f b6 ac 24 f0 00 00 00 84 c0", "test the map reset flag"),
        Point::mid_hook(
            0x12db0d2,
            "48 8b 05 9f 4d 06 01 48 8b d9 0f 29 b4 24 d0 01 00 00 49 8b f0 48 8b fa 4c 8b 88 00 1e 00 00 41 8b 49 2c",
            "map mode for all camera views",
            &MODE,
        )
        .uses(&[WORLD, World::MAP_MANAGER, InGameIdler::MODE]),
        Point::keep(0x12db0f5, "89 8c 24 20 02 00 00", "retain the mode across layer draws"),
        Point::mid_hook(0x12db112, "48 8b 05 cf 0c 15 01", "political terrain setting for the frame", &POLITICAL).uses(&[SETTINGS]),
        Point::keep(0x12db119, "33 c9 38 88 4a 01 00 00 0f 95 c1 ff c1 89 8c 24 38 02 00 00", "political terrain shader selector").uses(&[POLITICAL_TERRAIN]),
        Point::mid_hook(0x12dd3b8, "48 8b 05 29 ea 14 01", "province borders enabled for classification", &BORDER_LISTS).uses(&[SETTINGS]),
        Point::keep(0x12dd3bf, "4c 8b e2 4c 8b e9 80 b8 3a 01 00 00 00 0f 84 2e 02 00 00", "skip disabled border classification").uses(&[SHOW_BORDERS]),
        Point::mid_hook(0x12dddb0, "48 8b 05 31 e0 14 01", "province borders enabled for drawing", &BORDER_DRAW).uses(&[SETTINGS]),
        Point::keep(0x12dddb7, "4d 8b e0 0f 29 74 24 70 4c 8b ea 0f 28 f3 4c 8b f9 80 b8 3a 01 00 00 00 0f 84 13 01 00 00", "skip disabled border drawing")
            .uses(&[SHOW_BORDERS]),
        Point::mid_hook(0x12dd63c, "48 8b 05 95 28 06 01", "map dimensions for border culling", &BORDER_GRID).uses(&[MAP]),
        Point::keep(0x12dd643, "49 bd 25 49 92 24 49 92 24 49", "continue native border culling"),
        Point::keep(0x12dd66c, "8b 58 28 8b 78 2c", "border culling width and height").uses(&[WIDTH, HEIGHT]),
        Point::mid_hook(0x12e6ad7, "48 8b 05 9a 93 05 01", "select the terrain sampler by mode", &SAMPLER).uses(&[WORLD]),
        Point::keep(0x12e6ade, "44 8b 87 ac 00 00 00 48 8b 88 00 1e 00 00 83 79 2c 04 75 bb", "native mode four terrain shader").uses(&[
            TERRAIN_SHADER,
            World::MAP_MANAGER,
            InGameIdler::MODE,
        ]),
        Point::keep(0x12e6af2, "4c 8b 8a c8 01 00 00", "mode four terrain sampler"),
        Point::keep(0x12e6aad, "4c 8b 8a b8 01 00 00", "default terrain sampler"),
        Point::mid_hook(0x12e5d60, "4c 8b 15 71 a1 05 01", "map grid dimensions", &GRID).uses(&[MAP]),
        Point::keep(0x12e5d67, "4c 8b f1", "continue map grid update"),
        Point::keep(0x12e5d84, "41 8b 5a 28", "grid width").uses(&[WIDTH]),
        Point::keep(0x12e5daf, "41 8b 42 2c", "grid height").uses(&[HEIGHT]),
        Point::mid_hook_after_call(0x12e68eb, "4c 8b 35 e6 95 05 01", "terrain seasons", &SEASONS).uses(&[MAP]),
        Point::keep(0x12e68f2, "0f 57 c0 45 33 e4", "continue terrain setup"),
        Point::keep(0x12e6b14, "49 63 86 44 1b 00 00 48 8b 4c c2 28 48 89 4c 24 70 49 63 86 48 1b 00 00 48 8b 4c c2 28", "terrain season textures")
            .uses(&[FIRST, SECOND]),
        Point::mid_hook_after_call(0x12e6c55, "4c 8b 05 7c 92 05 01", "terrain map dimensions", &TERRAIN).uses(&[MAP]),
        Point::keep(0x12e6c5c, "33 d2 8b 8f c4 00 00 00", "continue terrain constants"),
        Point::keep(0x12e6c79, "f3 41 0f 10 8e 40 1b 00 00 f3 0f 11 4d 4c 45 8b 50 28 41 8b c2 45 8b 48 2c", "season blend and map size")
            .uses(&[BLEND, WIDTH, HEIGHT]),
        Point::keep(0x12e6cad, "49 8b 88 c8 06 00 00 49 2b 88 c0 06 00 00 8b f0 48 c1 f9 04", "shape array span for province texture coordinates")
            .uses(&[SHAPES, SHAPES + 8]),
        Point::mid_hook(0x12e0f49, "48 8b 1d 88 ef 05 01", "river and canal seasons", &RIVERS).uses(&[MAP]),
        Point::keep(0x12e0f50, "41 b9 01 00 00 00", "continue river setup"),
        Point::keep(0x12e0f8d, "48 63 83 44 1b 00 00 48 8b 4c c2 28 48 89 4d 80 48 63 83 48 1b 00 00 48 8b 4c c2 28 48 89 4d 88", "river season textures")
            .uses(&[FIRST, SECOND]),
        Point::keep(0x12e1013, "f3 0f 10 83 40 1b 00 00", "river season blend").uses(&[BLEND]),
        Point::mid_hook(0x12e71c7, "48 8b 0d 0a 8d 05 01", "water map dimensions", &WATER).uses(&[MAP]),
        Point::keep(0x12e71ce, "48 89 45 98", "continue water constants"),
        Point::keep(0x12e71e8, "48 8b 81 c8 06 00 00 48 2b 81 c0 06 00 00 66 0f 6e 41 28", "water shape span and width").uses(&[SHAPES, SHAPES + 8, WIDTH]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_views_share_the_same_border_and_uncolonized_terrain_settings() {
        let m = Memory { base: 0 };
        for (show, terrain) in [(0, 0), (0, 1), (1, 0), (1, 2)] {
            let mut frame = MapLayersSnapshot::default();
            frame.map.show_borders = show;
            frame.map.political_terrain = terrain;
            let frame = Arc::new(frame);
            let _draw = activate(&frame);
            for _ in 0..2 {
                let settings = values_or(SETTINGS);
                assert_eq!(m.u8(settings + SHOW_BORDERS).unwrap(), show);
                assert_eq!(m.u8(settings + POLITICAL_TERRAIN).unwrap(), terrain);
                assert_eq!(current().unwrap().show_borders, show != 0);
                assert_eq!(current().unwrap().political_terrain, terrain != 0);
            }
        }
        assert_eq!(current(), None);
    }

    #[test]
    fn nested_draws_pin_and_restore_their_own_map_values() {
        let mut first = MapLayersSnapshot::default();
        first.map.width = 5632;
        first.map.seasons = [3, 0];
        let first = Arc::new(first);
        let outer = activate(&first);
        let values = map_values();
        drop(first);
        {
            let other = Arc::new(MapLayersSnapshot::default());
            let _inner = activate(&other);
            assert_eq!(current().unwrap().width, 0);
            assert_ne!(map_values(), values);
        }
        assert_eq!(map_values(), values);
        assert_eq!(current().unwrap().seasons, [3, 0]);
        drop(outer);
        assert_eq!(current(), None);
    }
}
