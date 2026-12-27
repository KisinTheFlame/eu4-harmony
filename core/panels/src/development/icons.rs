//! Sprite replacement and dynamic modifier textures run on the GUI thread.
//! The simulation supplies only resolved sprite names and paths.
use super::{game_string, BTreeMap, GameText, IconNode, Point, Result, View, WidgetPass};
use eu4_harmony_core_native::{
    game_heap,
    objects::{
        gui::{classes, functions::FIND_SPRITE},
        GuiManager,
    },
    points::GameFunction,
};

const INSTITUTION_SPRITE: usize = 0x2b0;
const IMAGE: GameFunction<5> = GameFunction::at(0x1558840);
const IMAGE_DIMENSIONS: usize = 0x488;
const IMAGE_BYTES: usize = 0x220;
const SET_ICON_IMAGE: usize = 0x2a8;
const RESET: usize = 0x168;
const TINT: usize = 0x260;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10186e9usize, "ff 90 b0 02 00 00", "Institution button sprite").uses(&[INSTITUTION_SPRITE]),
        Point::method(classes::ICON, INSTITUTION_SPRITE, 0x15864b0, "Change an icon sprite"),
        Point::keep(IMAGE, "48 89 5c 24 10 48 89 6c 24 18 48 89 4c 24 08", "Create a modifier image"),
        Point::keep(0xf9e977usize, "b9 20 02 00 00", "Modifier image allocation").uses(&[IMAGE_BYTES]),
        Point::keep(0xf9e9d6usize, "4c 8b 83 88 04 00 00 66 44 89 84 24 a0 00 00 00 49 c1 e8 20", "Idea viewport dimensions").uses(&[IMAGE_DIMENSIONS]),
        Point::keep(0xf9ea3ausize, "4c 8b 81 a8 02 00 00 48 8b d3 48 8b c8 41 ff d0", "Assign a modifier image").uses(&[SET_ICON_IMAGE]),
        Point::method(classes::ICON, SET_ICON_IMAGE, 0x1586330, "Replace an icon's image and retire its previous node"),
        Point::keep(0xf9ea61usize, "4c 8b 81 68 01 00 00 33 d2", "Reset the modifier image").uses(&[RESET]),
        Point::keep(0xf9eaebusize, "41 ff 90 60 02 00 00", "Tint a locked idea").uses(&[TINT]),
    ]
}

pub fn sprite(w: &WidgetPass, object: usize, key: &[u8]) -> Result<()> {
    game_string::with_string(w.m, key, |at| w.set(object, INSTITUTION_SPRITE, &[object, at]))
}

pub fn texture(w: &WidgetPass, object: usize, path: &[u8]) -> Result<()> {
    if path.is_empty() {
        return sprite(w, object, b"GFX_idea_unknown");
    }
    image(w, object, path, false)
}

// Church aspect definitions can name either a sprite or a file. As in the
// game's church image builder, look up the sprite before using the fallback.
pub fn aspect_texture(w: &WidgetPass, object: usize, path: &[u8]) -> Result<()> {
    image(w, object, path, true)
}

fn image(w: &WidgetPass, object: usize, path: &[u8], aspect: bool) -> Result<()> {
    w.check()?;
    let m = w.m;
    let scene = GuiManager::current(m)?.ok_or("missing GUI manager")?.scene(m)?.ok_or("missing GUI scene")?.addr();
    let viewport = m.u64(scene + IMAGE_DIMENSIONS)?;
    let size = (viewport & 0xffff) | ((viewport >> 16) & 0xffff0000);
    let lookup = |key: &[u8]| game_string::with_string(m, key, |at| FIND_SPRITE.call(m, [scene, at]));
    let defined = if aspect { lookup(path)? } else { 0 };
    let fallback = if defined == 0 { lookup(b"GFX_idea_unknown")? } else { defined };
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
        w.set(object, SET_ICON_IMAGE, &[object, image])?;
        if !aspect {
            w.set(object, RESET, &[object, 0])?;
        }
        Ok(())
    })
}
pub(crate) fn tint(w: &WidgetPass, object: usize, unlocked: bool) -> Result<()> {
    w.set(object, TINT, &[object, if unlocked { 0 } else { 3 }])
}

// Replacing a modifier texture allocates a native image. Recolor the current
// image every pass, but replace it only when its published path changes.
#[derive(Default)]
pub(super) struct Artwork {
    previous: BTreeMap<usize, GameText>,
    current: BTreeMap<usize, GameText>,
}

impl Artwork {
    pub(super) fn begin(&mut self) {
        self.current.clear();
    }
    pub(super) fn finish(&mut self) {
        self.previous = std::mem::take(&mut self.current);
    }

    pub(super) fn sprite(&mut self, w: &WidgetPass, object: usize, key: &GameText) -> Result<()> {
        if self.previous.get(&object) != Some(key) {
            sprite(w, object, key.as_bytes())?;
        }
        self.current.insert(object, key.clone());
        Ok(())
    }

    pub(super) fn texture(&mut self, view: &mut View, node: IconNode, key: &GameText, unlocked: Option<bool>) -> Result<()> {
        view.paint(node, |w, icon| {
            if self.previous.get(&icon.0) != Some(key) {
                texture(w, icon.0, key.as_bytes())?;
            }
            self.current.insert(icon.0, key.clone());
            if let Some(unlocked) = unlocked {
                tint(w, icon.0, unlocked)?;
            }
            Ok(())
        })?;
        Ok(())
    }

    pub(super) fn image(&mut self, view: &mut View, node: IconNode, key: &GameText) -> Result<()> {
        view.paint(node, |w, icon| self.sprite(w, icon.0, key))?;
        Ok(())
    }
}
