//! What the game draws text with: fonts, their pages in the texture manager,
//! and the renderer that makes textures (docs/game/interface/unicode-text.md,
//! font-textures.md).
pub use super::generated::text::*;
use crate::{
    game_string,
    points::{GameFunction, Point},
};

impl Renderer {
    /// Begins a scene on the renderer (`rcx` renderer).
    pub const SCENE_BEGINS: usize = 0x16d4e00;
    /// Ends a scene on the renderer (`rcx` renderer).
    pub const SCENE_ENDS: usize = 0x16d4e50;
}

impl BitmapFont {
    /// Vtable RVA of `CBitmapFont`.
    pub const CLASS: usize = 0x1d99120;
    /// Vtable offset of `(font, text, len, formatting) -> width`.
    pub const GET_WIDTH: usize = 0x60;
    /// RVA of `CBitmapFont::GetWidth`.
    pub const GET_WIDTH_FN: usize = 0x159b7c0;
    /// Byte length field of [`Self::HIDPI_NAME`] (`std::string::_Mysize`).
    pub const HIDPI_LEN: usize = Self::HIDPI_NAME + game_string::SIZE;
    /// Distance from [`Self::OWN_GLYPHS`] to [`Self::SCALE`].
    pub const SCALE_FROM_GLYPHS: usize = Self::SCALE - Self::OWN_GLYPHS;
    /// Number of cached text layout slots at [`Self::TEXT_KEYS`].
    pub const TEXT_SLOTS: usize = 40;
}

impl GraphicalMap {
    /// Rebuilds every country's map name mesh when [`Self::NAMES_FONT`] is set
    /// and marks map names due for refresh: `(map)`.
    pub const REBUILD_NAMES: GameFunction<1> = GameFunction::at(0x10a4680);
}

/// A glyph record as `CBitmapFont` stores it (16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FontGlyph {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub x_offset: i16,
    pub y_offset: i16,
    pub advance: i16,
    /// Whether kerning pairs start with this glyph; the game reads it.
    pub kerned: u8,
    pub page: u8,
}
const _: () = assert!(std::mem::size_of::<FontGlyph>() == 16);

/// One pre-parsed above-0xFF glyph entry passed between `speed` and `text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HighGlyph {
    pub scalar: u32,
    pub glyph: FontGlyph,
}

pub fn points() -> Vec<Point> {
    vec![
        // Looking a font up by name: each font's name, its size and its
        // capacity, against the name asked for.
        Point::keep(
            0x14db450usize,
            "48 8b 33 48 8d 4e 18 48 8b d7 49 83 fe 10 72 03 48 8b 17 4c 8b 41 10 48 83 79 18 10 72 03 48 8b 09 4d 3b c7 75 09",
            "font lookup by name",
        )
        .uses(&[BitmapFont::NAME, game_string::SIZE, game_string::CAPACITY]),
        // The `.gfx` key `color`, read as hex into the font, and main text
        // splitting it into the channels it draws with.
        Point::keep(0x1594b46usize, "4c 8d 41 58 48 8d 8b 44 04 00 00", "font color key").uses(&[BitmapFont::COLOR]),
        Point::keep(0x1598997usize, "41 8b 4e 58 44 0f b6 c9", "font color drawn").uses(&[BitmapFont::COLOR]),
        Point::keep(0x1595cf2usize, "49 89 84 ff 20 01 00 00", "font own glyph table").uses(&[BitmapFont::OWN_GLYPHS]),
        Point::keep(0x159ba20usize, "66 0f 6e 81 60 09 00 00 0f 5b c0 f3 0f 59 81 68 09 00 00", "font line height and scale")
            .uses(&[BitmapFont::LINE_HEIGHT, BitmapFont::SCALE]),
        Point::method(BitmapFont::CLASS, BitmapFont::GET_WIDTH, BitmapFont::GET_WIDTH_FN, "font text width method"),
        Point::keep(
            0x153618cusize,
            "48 8b 96 98 00 00 00 41 0f b7 0e 03 4a 38 8b c5 85 c9 66 0f 4f c1 66 41 89 06 41 0f b7 46 02 03 42 3c",
            "font caret pixel offsets",
        )
        .uses(&[BitmapFont::OFFSET_X, BitmapFont::OFFSET_Y]),
        // Made 1.0, through the glyph table in rdi.
        Point::keep(0x1594663usize, "c7 87 48 08 00 00 00 00 80 3f", "font scale made").uses(&[BitmapFont::SCALE_FROM_GLYPHS]),
        // The page load reads the interface scale through the context.
        Point::keep(0x15953f5usize, "48 8b 41 48 f3 0f 10 80 00 26 03 00", "font load interface scale")
            .uses(&[BitmapFont::CONTEXT, GraphicsContext::INTERFACE_SCALE]),
        // The font's page load: the page's index, then through the context
        // the manager, its entries and the entry's size, kept as the page's.
        Point::keep(
            0x15954b0usize,
            "89 87 70 09 00 00 48 8b 4f 48 48 8b 89 80 04 00 00 85 c0 78 2c 48 8b 51 08 48 8b 49 10 48 2b ca 48 c1 f9 03 \
             49 b8 39 8e e3 38 8e e3 38 8e 49 0f af c8 3b c1 7d 0b 8b c0 48 8d 1c c0 48 8b 5c da 28 48 89 9f 78 09 00 00",
            "font page lookup",
        )
        .uses(&[
            BitmapFont::PAGE_INDEX,
            BitmapFont::CONTEXT,
            GraphicsContext::TEXTURE_MANAGER,
            TextureManager::ENTRIES,
            TextureManager::ENTRIES + 8,
            TextureEntry::DIMENSIONS,
            BitmapFont::PAGE_SIZE,
        ]),
        // Main text looking for a text it keeps: each slot's key against
        // the text's, and the first slot whose key is 0 taken if none is.
        Point::keep(
            0x1598de8usize,
            "49 8d 96 28 3a 00 00 90 44 8b 02 45 3b c3 0f 84 f7 23 00 00 41 83 fd ff 75 13 45 85 c0 75 0e 44 8b e8 89 85 58 23 00 00 \
             f2 44 0f 11 19 ff c0 48 83 c2 04 48 83 c1 08 83 f8 28",
            "font text cache keys",
        )
        .uses(&[BitmapFont::TEXT_KEYS, BitmapFont::TEXT_SLOTS]),
        Point::keep(0x16c2e84usize, "49 8b 4f 60", "texture manager renderer").uses(&[TextureManager::RENDERER]),
        Point::keep(
            GraphicalMap::REBUILD_NAMES,
            "40 53 48 83 ec 20 48 83 b9 d0 04 00 00 00 48 8b d9 74 12 e8 d8 ab 00 00 c6 83 a0 25 00 00 01",
            "map names built again",
        )
        .uses(&[GraphicalMap::NAMES_FONT]),
        // Presenting a frame through the renderer's device.
        Point::keep(0x16d4db6usize, "48 8b d9 48 c7 44 24 20 00 00 00 00 48 8b 49 08 45 33 c9 45 33 c0 33 d2 48 8b 01 ff 90 88 00 00 00", "renderer device")
            .uses(&[Renderer::DEVICE]),
        // Showing an element's text texture: the texture set for the draw,
        // the size the mesh is built from, and the first vertex and the
        // extent the mesh builder keeps.
        Point::keep(0x1551ac3usize, "4c 8d 83 78 02 00 00", "text texture shown").uses(&[TextTexture::TEXTURE]),
        Point::keep(0x155209eusize, "8b 89 80 02 00 00", "text texture mesh width").uses(&[TextTexture::SIZE]),
        Point::keep(0x1552050usize, "44 8b 81 84 02 00 00", "text texture mesh height").uses(&[TextTexture::SIZE + 4]),
        Point::keep(0x1552309usize, "f3 0f 11 93 c8 02 00 00", "text texture mesh corner x").uses(&[TextTexture::CORNER]),
        Point::keep(0x155232eusize, "f3 44 0f 11 8b cc 02 00 00", "text texture mesh corner y").uses(&[TextTexture::CORNER + 4]),
        Point::keep(0x1552498usize, "f3 0f 11 bb d0 02 00 00", "text texture mesh extent x").uses(&[TextTexture::EXTENT]),
        Point::keep(0x15524c7usize, "f3 44 0f 11 83 d4 02 00 00", "text texture mesh extent y").uses(&[TextTexture::EXTENT + 4]),
    ]
}
