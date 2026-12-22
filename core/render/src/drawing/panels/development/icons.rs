//! Sprite replacement and dynamic modifier textures run on the GUI thread.
//! The simulation supplies only resolved sprite names and paths.
use super::{game_string, Point, Result, WidgetPass};
use eu4_harmony_core_native::{
    game_heap,
    objects::{gui::classes, GuiManager},
    points::GameFunction,
};

const INSTITUTION_SPRITE: usize = 0x2b0;
const LOOKUP: GameFunction<2> = GameFunction::at(0x14df580);
const IMAGE: GameFunction<5> = GameFunction::at(0x1558840);
const IMAGE_DIMENSIONS: usize = 0x488;
const IMAGE_BYTES: usize = 0x220;
const SET_IMAGE: usize = 0x2a8;
const RESET: usize = 0x168;
const TINT: usize = 0x260;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10186e9usize, "ff 90 b0 02 00 00", "Institution button sprite").uses(&[INSTITUTION_SPRITE]),
        Point::method(classes::ICON, INSTITUTION_SPRITE, 0x15864b0, "Change an icon sprite"),
        Point::keep(LOOKUP, "48 89 5c 24 18 48 89 7c 24 20 41 56 48 83 ec 20", "Look up the idea fallback sprite"),
        Point::keep(IMAGE, "48 89 5c 24 10 48 89 6c 24 18 48 89 4c 24 08", "Create a modifier image"),
        Point::keep(0xf9e977usize, "b9 20 02 00 00", "Modifier image allocation").uses(&[IMAGE_BYTES]),
        Point::keep(0xf9e9d6usize, "4c 8b 83 88 04 00 00 66 44 89 84 24 a0 00 00 00 49 c1 e8 20", "Idea viewport dimensions").uses(&[IMAGE_DIMENSIONS]),
        Point::keep(0xf9ea3ausize, "4c 8b 81 a8 02 00 00 48 8b d3 48 8b c8 41 ff d0", "Assign a modifier image").uses(&[SET_IMAGE]),
        Point::keep(0xf9ea61usize, "4c 8b 81 68 01 00 00 33 d2", "Reset the modifier image").uses(&[RESET]),
        Point::keep(0xf9eaebusize, "41 ff 90 60 02 00 00", "Tint a locked idea").uses(&[TINT]),
    ]
}

pub(super) fn sprite(w: &WidgetPass, object: usize, key: &[u8]) -> Result<()> {
    game_string::with_string(w.m, key, |at| w.set(object, INSTITUTION_SPRITE, &[object, at]))
}

pub(super) fn texture(w: &WidgetPass, object: usize, path: &[u8]) -> Result<()> {
    if path.is_empty() {
        return sprite(w, object, b"GFX_idea_unknown");
    }
    w.check()?;
    let m = w.m;
    let scene = GuiManager::current(m)?.ok_or("missing GUI manager")?.scene(m)?.ok_or("missing GUI scene")?.addr();
    let viewport = m.u64(scene + IMAGE_DIMENSIONS)?;
    let size = (viewport & 0xffff) | ((viewport >> 16) & 0xffff0000);
    let fallback = game_string::with_string(m, b"GFX_idea_unknown", |at| LOOKUP.call(m, [scene, at]))?;
    game_string::with_string(m, path, |at| {
        w.check()?;
        let storage = game_heap::new(m, IMAGE_BYTES)?;
        let image = match IMAGE.call(m, [storage, size as usize, at, fallback, scene]) {
            Ok(image) => image,
            Err(error) => {
                game_heap::delete(m, storage, IMAGE_BYTES)?;
                return Err(error);
            }
        };
        w.set(object, SET_IMAGE, &[object, image])?;
        w.set(object, RESET, &[object, 0])
    })
}
pub(super) fn tint(w: &WidgetPass, object: usize, unlocked: bool) -> Result<()> {
    w.set(object, TINT, &[object, if unlocked { 0 } else { 3 }])
}
