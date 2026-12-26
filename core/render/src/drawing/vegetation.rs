//! Tree instances change with the world. Cell culling, distance sorting,
//! LOD selection, shadows and drawing remain native and run for each camera.
pub(super) mod instances;

use super::{
    map::{self, BLEND, POLITICAL_TERRAIN as POLITICAL},
    SETTINGS,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::mid_hook::MidContext;
use eu4_harmony_core_native::objects::campaign::globals::{MAP, WORLD};
use eu4_harmony_core_native::points::Point;
use std::cell::Cell;
use std::sync::Arc;

const TREES: usize = 0xe8;
const SHOW: usize = 0x13b;
const HIDE_MAIN: usize = 0x233ff2e;
const WIDTH: usize = 0x28;
const FRACTION: usize = 0x1b4c;
const DAY: usize = 0x1b50;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::mid_hook(0x12dac2b, "74 0f 48 8d 8b e8 00 00 00", "prepare tree cells when enabled in this frame", &PREPARE).uses(&[TREES]),
        Point::keep(0x12dac34, "48 8b d6 e8 c4 df 00 00", "prepare trees for the current camera"),
        Point::keep(0x12dac3c, "80 bf 38 01 00 00 00 74 13", "terrain settings after tree preparation"),
        Point::mid_hook(0x12e8c13, "4c 8b 05 be 72 05 01", "tree cell grid dimensions", &GRID).uses(&[MAP]),
        Point::keep(0x12e8c1a, "48 8b da f3 0f 10 05 8f 8d ad 00", "tree camera before grid division"),
        Point::keep(0x12e8c39, "45 8b 48 2c 41 8b 40 28", "tree grid height and width").uses(&[WIDTH, WIDTH+4]),
        Point::keep(0x12e8c6e, "41 8b 40 28", "map width for tree cell spacing").uses(&[WIDTH]),
        Point::mid_hook(0x12e9165, "48 8b 05 0c 6d 05 01", "tree visibility in map views", &MAIN).uses(&[WORLD]),
        Point::keep(0x12e916c, "48 8b 90 00 1e 00 00 48 8b 05 6e 2c 14 01 8b 4a 2c", "native tree map mode and settings").uses(&[SETTINGS]),
        Point::keep(0x12e917d, "85 c9 74 12 83 f9 01 75 09 80 b8 4a 01 00 00 00 75 04 32 d2 eb 02 b2 01 80 b8 3b 01 00 00 00 0f 84 42 09 00 00 84 d2 0f 84 3a 09 00 00 80 b8 4a 01 00 00 00 74 0b 83 f9 01 75 06 44 0f b6 e1 eb 03 45 32 e4 80 3d 66 6d 05 01 00 0f 85 16 09 00 00", "map mode, political tree filter and map-only suppression").uses(&[POLITICAL, SHOW, HIDE_MAIN]),
        Point::keep(0x12e91ce, "48 8b 83 50 08 00 00", "visible tree batch selection"),
        Point::keep(0x12e9ae4, "48 8d a5 a8 00 00 00", "tree draw epilogue"),
        Point::mid_hook(0x12e9b34, "48 8b 05 3d 63 05 01", "tree visibility in the shadow pass", &SHADOW).uses(&[WORLD]),
        Point::keep(0x12e9b3b, "4c 8b 88 00 1e 00 00 48 8b 05 9f 22 14 01 41 8b 49 2c", "native shadow mode and settings").uses(&[SETTINGS]),
        Point::keep(0x12e9b4d, "85 c9 74 12 83 f9 01 75 09 80 b8 4a 01 00 00 00 75 04 32 d2 eb 02 b2 01 80 b8 3b 01 00 00 00 0f 84 20 07 00 00 84 d2 0f 84 18 07 00 00 80 b8 4a 01 00 00 00 74 0b 83 f9 01 75 06 44 0f b6 e1 eb 03 45 32 e4", "shadow tree filter").uses(&[POLITICAL, SHOW]),
        Point::keep(0x12e9b91, "48 8b 53 30 48 8b ce", "shadow tree rendering begins"),
        Point::keep(0x12ea292, "48 8b 9d 90 00 00 00", "tree shadow epilogue"),
        Point::mid_hook(0x12e9646, "48 8b 3d 8b 68 05 01", "tree season and shader time", &SEASON).uses(&[MAP]),
        Point::keep(0x12e964d, "48 63 87 44 1b 00 00 48 8b 4c c2 28 48 89 4d 10 48 63 87 48 1b 00 00 48 8b 4c c2 28 48 89 4d 18", "tree season texture indices").uses(&[BLEND+4, BLEND+8]),
        Point::keep(0x12e9813, "8b 87 50 1b 00 00 4c 8d 45 50 f3 0f 10 97 4c 1b 00 00 41 b9 ff ff ff ff f3 0f 10 87 40 1b 00 00", "season blend and fractional shader time").uses(&[DAY, FRACTION, BLEND]),
    ];
    points.extend(instances::points());
    points
}

#[derive(Default, Clone)]
pub(super) struct Snapshot {
    batches: Arc<instances::Batches>,
    values: Values,
}

#[derive(Clone, Copy, Default)]
struct Values {
    enabled: bool,
    hide_main: bool,
    fraction: u32,
    day: i32,
}

impl Snapshot {
    pub(super) fn capture(m: &Memory, layers: usize) -> Result<Self> {
        let settings = m.ptr(m.at(SETTINGS))?;
        let map = m.ptr(m.at(MAP))?;
        let values =
            Values { enabled: m.u8(settings + SHOW)? != 0, hide_main: m.u8(m.at(HIDE_MAIN))? != 0, fraction: m.u32(map + FRACTION)?, day: m.i32(map + DAY)? };
        Ok(Self { batches: instances::capture(m, layers + TREES)?, values })
    }
}

// The native functions use two small, disjoint parts of CMap. Keep their
// exact layouts and raw float bits. The game forms addresses only with the
// displacements checked above and never stores either register.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Dimensions {
    width: u32,
    height: u32,
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Season {
    blend: u32,
    indices: [i32; 2],
    fraction: u32,
    day: i32,
}
const _: () = {
    assert!(std::mem::size_of::<Dimensions>() == 8);
    assert!(std::mem::offset_of!(Season, indices) == 4);
    assert!(std::mem::offset_of!(Season, fraction) == FRACTION - BLEND);
    assert!(std::mem::offset_of!(Season, day) == DAY - BLEND);
};

#[derive(Default, Clone, Copy)]
struct Draw {
    active: bool,
    enabled: bool,
    visible: bool,
    political: bool,
    hide_main: bool,
    dimensions: Dimensions,
    season: Season,
}

impl Draw {
    fn from_frame(values: Values, map: map::State) -> Self {
        let political = map.mode == 1 && map.political_terrain;
        Self {
            active: true,
            enabled: values.enabled,
            visible: values.enabled && (map.mode == 0 || political),
            political,
            hide_main: values.hide_main,
            dimensions: Dimensions { width: map.width, height: map.height },
            season: Season { blend: map.blend, indices: map.seasons, fraction: values.fraction, day: values.day },
        }
    }

    fn filter(self, shadow: bool) -> Option<usize> {
        (self.visible && (shadow || !self.hide_main)).then_some(self.political as usize)
    }
}

thread_local! { static DRAW: Cell<Draw> = Cell::default(); }

pub(super) fn activate(frame: &Snapshot) -> impl Drop {
    struct Restore(Draw, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            DRAW.set(self.0);
        }
    }
    let map = map::current().expect("tree drawing requires an active map snapshot");
    let draw = Draw::from_frame(frame.values, map);
    Restore(DRAW.replace(draw), std::marker::PhantomData)
}

mid_hook! {
    PREPARE(ctx) -> Trees = 0x12dac34, Terrain = 0x12dac3c => {
        let draw = DRAW.get();
        let enabled = if draw.active { draw.enabled } else { ctx.rflags() & MidContext::ZF == 0 };
        if enabled {
            ctx.rcx = ctx.rbx + TREES;
            Exit::Trees
        } else {
            Exit::Terrain
        }
    }
}

mid_hook! {
    GRID(ctx) -> Continue = 0x12e8c1a => {
        ctx.r8 = DRAW.with(|draw| if draw.get().active {
            // The two width loads and the height load precede reuse of r8.
            unsafe { (&raw const (*draw.as_ptr()).dimensions) as usize - WIDTH }
        } else {
            unsafe { *(eu4_harmony_core_native::hooked_memory().at(MAP) as *const usize) }
        });
        Exit::Continue
    }
}

mid_hook! {
    MAIN(ctx) -> Native = 0x12e916c, Draw = 0x12e91ce, End = 0x12e9ae4 => {
        let draw = DRAW.get();
        if !draw.active {
            ctx.rax = unsafe { *(eu4_harmony_core_native::hooked_memory().at(WORLD) as *const usize) };
            Exit::Native
        } else if let Some(filter) = draw.filter(false) {
            ctx.r12 = filter;
            Exit::Draw
        } else {
            Exit::End
        }
    }
}

mid_hook! {
    SHADOW(ctx) -> Native = 0x12e9b3b, Draw = 0x12e9b91, End = 0x12ea292 => {
        let draw = DRAW.get();
        if !draw.active {
            ctx.rax = unsafe { *(eu4_harmony_core_native::hooked_memory().at(WORLD) as *const usize) };
            Exit::Native
        } else if let Some(filter) = draw.filter(true) {
            ctx.r12 = filter;
            Exit::Draw
        } else {
            Exit::End
        }
    }
}

mid_hook! {
    SEASON(ctx) -> Continue = 0x12e964d => {
        ctx.rdi = DRAW.with(|draw| if draw.get().active {
            unsafe { (&raw const (*draw.as_ptr()).season) as usize - BLEND }
        } else {
            unsafe { *(eu4_harmony_core_native::hooked_memory().at(MAP) as *const usize) }
        });
        Exit::Continue
    }
}

pub(super) fn submit(m: &Memory, frame: &Snapshot) -> Result<()> {
    instances::submit(m, &frame.batches)
}
pub(super) fn pending() -> bool {
    instances::pending()
}
pub(super) fn superseded() -> bool {
    instances::superseded()
}
pub(super) fn flush_inline(m: &Memory) {
    instances::flush_inline(m);
}
pub(super) fn drain(m: &Memory) {
    flush_inline(m);
}
pub(super) fn reset() {
    instances::unpublish();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_selection_preserves_terrain_political_and_shadow_rules() {
        let draw = |mode, political, enabled, hide_main| {
            Draw::from_frame(Values { enabled, hide_main, ..Values::default() }, map::State { mode, political_terrain: political, ..map::State::default() })
        };
        assert_eq!(draw(0, true, true, false).filter(false), Some(0));
        assert_eq!(draw(1, true, true, false).filter(false), Some(1));
        assert_eq!(draw(1, false, true, false).filter(false), None);
        assert_eq!(draw(0, true, false, false).filter(true), None);
        assert_eq!(draw(12, true, true, false).filter(false), None);
        assert_eq!(draw(0, false, true, true).filter(false), None);
        assert_eq!(draw(0, false, true, true).filter(true), Some(0));
    }
}
