//! A text box hands its values to the font. Keep the four font calls
//! together: the font owns mutable colors and a 40-slot vertex cache, and
//! even a hit can move buffers between slots or load a texture page.
use super::{DRAW, STATE, TEXT_RENDERER, TIME, TRANSFORM, ZERO};
use eu4_harmony_core_native::{
    game_string, game_text,
    memory::Memory,
    objects::{BitmapFont, GuiTextRenderer},
    points::Point,
};

use eu4_harmony_core_text::unicode;

const PRIMARY: usize = 0x88;
const SECONDARY: usize = 0x90;
const DRAW_TEXT: usize = 0x50;
const RESTORE: usize = 0xa0;

const TEXT: usize = 0x1b0;
const COLOR: usize = 0x1d0;
const SECOND_COLOR: usize = 0x1f8;
const BORDER: usize = 0x230;
const HORIZONTAL: usize = 0x244;
const VERTICAL: usize = 0x248;
const FONT: usize = 0x258;
const BOUNDS: usize = 0x260;
const OFFSET_Y: usize = 0x274;
const INNER_CLIP: usize = 0x278;
const EFFECT: usize = 0x27c;
const FORMATTING: usize = 0x280;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::method(TEXT_RENDERER, DRAW, 0x15f3f20, "draw text box"),
        Point::method(TEXT_RENDERER, STATE, ZERO, "constant text box state"),
        Point::method(TEXT_RENDERER, TIME, 0xe3f90, "constant text box time"),
        Point::keep(0x10b2a84, "48 8d 05 e5 46 ca 00 48 89 03", "game font class").uses(&[BitmapFont::GAME_CLASS]),
        Point::keep(0x15944c9, "48 8d 05 50 4c 80 00 48 89 01", "bitmap font class").uses(&[BitmapFont::CLASS]),
        Point::keep(0x15f3f36, "66 0f 6e 81 24 02 00 00 49 8b f1 0f 5b c0 4c 8b f2 49 8b e8 48 8d 97 d0 01 00 00 f3 0f 58 81 74 02 00 00 f3 44 0f 2c d0", "text box scroll offset and primary color")
            .uses(&[GuiTextRenderer::POS + 4, COLOR, OFFSET_Y]),
        Point::keep(0x15f3f67, "44 8b 89 20 02 00 00 44 89 91 64 02 00 00", "text box local coordinates").uses(&[GuiTextRenderer::POS, BOUNDS + 4]),
        Point::keep(0x15f3f84, "44 89 89 60 02 00 00 8b 81 38 02 00 00 89 81 68 02 00 00 8b 81 3c 02 00 00 89 81 6c 02 00 00", "text box draw bounds")
            .uses(&[BOUNDS, GuiTextRenderer::WIDTH, GuiTextRenderer::HEIGHT, BOUNDS + 8, BOUNDS + 12]),
        Point::keep(0x15f3fa3, "48 8b 89 58 02 00 00 48 8b 01 ff 90 88 00 00 00 48 8b 8f 58 02 00 00 48 8d 97 f8 01 00 00 48 8b 01 ff 90 90 00 00 00 80 bf 78 02 00 00 00 0f 84 6d 01 00 00", "font colors and optional inner scissor")
            .uses(&[FONT, PRIMARY, SECOND_COLOR, SECONDARY, INNER_CLIP]),
        Point::keep(0x15f4144, "0f b6 87 80 02 00 00 4c 8d 87 4c 02 00 00 48 8b 8f 58 02 00 00 48 8d 97 b0 01 00 00 0f 10 87 60 02 00 00 44 8b 8f 48 02 00 00 88 44 24 50 8b 87 7c 02 00 00 4c 8b 11 89 44 24 48", "font text, bounds, alignment and effect")
            .uses(&[FORMATTING, GuiTextRenderer::PARENT_SIZE, FONT, TEXT, BOUNDS, VERTICAL, EFFECT]),
        Point::keep(0x15f417f, "48 8b 87 30 02 00 00 4c 89 44 24 40 44 8b 87 44 02 00 00 48 89 44 24 38 48 8d 44 24 60 48 89 44 24 30 8b 87 40 02 00 00 48 89 74 24 28 89 44 24 20 0f 29 44 24 60 41 ff 52 50", "font border, orientation, transform and draw")
            .uses(&[BORDER, HORIZONTAL, GuiTextRenderer::ORIENTATION, DRAW_TEXT]),
        Point::keep(0x15f41d2, "48 8b 8f 58 02 00 00 48 8b 01 ff 90 a0 00 00 00 f3 0f 2c 4e 30", "restore font and read world x").uses(&[RESTORE, 0x30]),
        Point::keep(0x15f41fd, "89 8f 60 02 00 00 8b 8f 3c 02 00 00 66 0f 6e c1 0f 5b c0 f3 0f 5c 46 34 89 8f 6c 02 00 00 f3 0f 2c c0 89 87 64 02 00 00 8b 87 38 02 00 00 89 87 68 02 00 00", "restore text box bounds from the transform")
            .uses(&[BOUNDS, GuiTextRenderer::HEIGHT, 0x34, BOUNDS + 12, BOUNDS + 4, GuiTextRenderer::WIDTH, BOUNDS + 8]),
        Point::keep(0x159bacc, "41 8b 40 08 41 89 41 70 41 0f 10 40 10 41 0f 11 41 78 41 0f b6 40 20 41 88 81 88 00 00 00 c3", "primary font color fields").uses(&[8, 0x10, 0x20]),
        Point::keep(0x159baf0, "8b 42 08 89 81 c0 00 00 00 0f 10 42 10 0f 11 81 c8 00 00 00 0f b6 42 20 88 81 d8 00 00 00 c3", "secondary font color fields").uses(&[8, 0x10, 0x20]),
    ];
    for class in [BitmapFont::GAME_CLASS, BitmapFont::CLASS] {
        points.extend([
            Point::method(class, PRIMARY, 0x159ba40, "set primary font color"),
            Point::method(class, SECONDARY, 0x159baf0, "set secondary font color"),
            Point::method(class, DRAW_TEXT, 0x15988e0, "draw text directly"),
            Point::method(class, RESTORE, 0x159bbc0, "restore font color"),
        ]);
    }
    points
}

// Only the fields consumed by the two setters. Neither needs the original
// object's vtable, and copying its padding would read uninitialized bytes.
#[repr(C)]
struct Color {
    unused: usize,
    kind: u32,
    reserved: u32,
    rgba: [u32; 4],
    active: u8,
}

impl Color {
    unsafe fn read(at: usize) -> Self {
        Self { unused: 0, kind: *((at + 8) as *const u32), reserved: 0, rgba: *((at + 0x10) as *const [u32; 4]), active: *((at + 0x20) as *const u8) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Border {
    x: i32,
    y: i32,
}

#[repr(C)]
struct ParentSize {
    width: i32,
    height: i32,
}

type GameString = [usize; game_string::OBJECT / 8];

// The game grows this string only when the next label needs more space.
// Each draw list has its own, including on reentry. Nothing in the font
// retains the string after +0x50: its cache stores a hash and vertices.
pub(super) struct LongText(GameString);

impl Default for LongText {
    fn default() -> Self {
        Self(game_string::empty())
    }
}

impl LongText {
    fn capacity(&self) -> usize {
        self.0[game_string::CAPACITY / size_of::<usize>()]
    }

    fn copy(&mut self, m: &Memory, bytes: &[u8]) -> Result<&GameString, String> {
        if bytes.len() > self.capacity() {
            // Only growth can throw. Leave the old string intact until
            // the game has allocated and filled its replacement.
            let mut next = game_string::empty();
            game_string::append_checked(m, next.as_mut_ptr() as usize, bytes)?;
            *self = Self(next);
        } else {
            unsafe { game_string::assign(self.0.as_mut_ptr().cast(), bytes) };
        }
        Ok(&self.0)
    }
}

impl Drop for LongText {
    fn drop(&mut self) {
        if self.capacity() > game_string::INLINE {
            unsafe { game_string::destroy(self.0.as_mut_ptr().cast()) };
        }
    }
}

struct Packet<'a> {
    color: Color,
    secondary: Color,
    text: &'a GameString,
    horizontal: i32,
    vertical: i32,
    orientation: i32,
    transform: [f32; 16],
    bounds: Bounds,
    border: Border,
    parent: ParentSize,
    effect: i32,
    formatting: u8,
}

impl Packet<'_> {
    fn submit(self, font: usize) {
        type Set = unsafe extern "C" fn(usize, *const Color);
        type Draw = unsafe extern "C" fn(usize, *const usize, i32, i32, i32, *const f32, *const Bounds, Border, *const ParentSize, i32, u8);
        unsafe {
            let table = *(font as *const usize);
            let primary = *((table + PRIMARY) as *const Set);
            let secondary = *((table + SECONDARY) as *const Set);
            let draw = *((table + DRAW_TEXT) as *const Draw);
            let restore = *((table + RESTORE) as *const unsafe extern "C" fn(usize));
            primary(font, &self.color);
            secondary(font, &self.secondary);
            let bytes = game_string::text(self.text.as_ptr().cast());
            unicode::with_reused_text(bytes, || {
                draw(
                    font,
                    self.text.as_ptr(),
                    self.horizontal,
                    self.vertical,
                    self.orientation,
                    self.transform.as_ptr(),
                    &self.bounds,
                    self.border,
                    &self.parent,
                    self.effect,
                    self.formatting,
                )
            });
            if super::current() {
                restore(font);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Counts {
    pub empty: usize,
    pub short: usize,
    pub long: usize,
    pub color: usize,
    pub icon: usize,
    pub other: usize,
    pub lines: usize,
    pub clip: usize,
    pub font: usize,
    pub length: usize,
    pub copy_error: usize,
    pub flag: usize,
    pub incomplete: usize,
}

impl Counts {
    // Count just the first marker per accepted label. Only the game
    // interprets its payload. A UTF-8 continuation can look like a marker.
    fn record(&mut self, bytes: &[u8], formatting: bool) {
        match bytes.len() {
            0 => self.empty += 1,
            1..=game_string::INLINE => self.short += 1,
            _ => self.long += 1,
        }
        for (_, range) in game_text::chars(bytes) {
            match bytes[range.start] {
                b'\n' | b'\r' => self.lines += 1,
                0xa7 if formatting => self.color += 1,
                0xa3 if formatting => self.icon += 1,
                b'$' | b'{' | 0xa4 if formatting => self.other += 1,
                _ => continue,
            }
            break;
        }
    }
}

// Layout copies one more byte after $ or a color marker. The drawing
// pass consumes two after an opening brace. A currency digit is optional.
fn incomplete(bytes: &[u8]) -> bool {
    bytes[bytes.len().saturating_sub(2)..].contains(&b'{')
        || bytes.last() == Some(&b'$')
        || (bytes.last() == Some(&0xa7) && game_text::char_before(bytes, bytes.len()).is_some_and(|(_, start)| start + 1 == bytes.len()))
}

fn truncate(value: f32) -> i32 {
    use std::arch::x86_64::{_mm_cvttss_si32, _mm_set_ss};
    unsafe { _mm_cvttss_si32(_mm_set_ss(value)) }
}

pub(super) fn draw(m: &Memory, node: usize, long_text: &mut LongText, counts: &mut Counts) -> bool {
    // As in 0x15f3f20 the current list entry remains live through the
    // synchronous font call. Reject before changing the node or the font.
    unsafe {
        if *((node + INNER_CLIP) as *const u8) != 0 {
            counts.clip += 1;
            return false;
        }
        let font = *((node + FONT) as *const usize);
        if font == 0 || !matches!((*(font as *const usize)).wrapping_sub(m.base), BitmapFont::GAME_CLASS | BitmapFont::CLASS) {
            counts.font += 1;
            return false;
        }
        let bytes = game_string::text((node + TEXT) as *const u8);
        // 0x15989d8 caps the hash and layout at 32000, but the error
        // logger can read the full string. Never pass a truncated copy.
        if bytes.len() > 32000 {
            counts.length += 1;
            return false;
        }
        let formatting = *((node + FORMATTING) as *const u8);
        if formatting != 0 {
            // Flags can reach the country manager. Neither layout nor
            // drawing can introduce an ASCII @ absent from the input.
            if bytes.contains(&b'@') {
                counts.flag += 1;
                return false;
            }
            if incomplete(bytes) {
                counts.incomplete += 1;
                return false;
            }
        }
        let mut inline;
        let text = if bytes.len() <= game_string::INLINE {
            inline = game_string::empty();
            game_string::set_inline(inline.as_mut_ptr().cast(), bytes);
            &inline
        } else {
            match long_text.copy(m, bytes) {
                Ok(text) => text,
                Err(error) => {
                    counts.copy_error += 1;
                    log_once!("drawing: could not copy GUI text: {error}");
                    return false;
                }
            }
        };
        if cfg!(any(test, feature = "dev")) {
            counts.record(bytes, formatting != 0);
        }
        let width = *((node + GuiTextRenderer::WIDTH) as *const i32);
        let height = *((node + GuiTextRenderer::HEIGHT) as *const i32);
        let bounds = Bounds {
            x: *((node + GuiTextRenderer::POS) as *const i32),
            y: truncate(*((node + GuiTextRenderer::POS + 4) as *const i32) as f32 + *((node + OFFSET_Y) as *const f32)),
            width,
            height,
        };
        let packet = Packet {
            text,
            bounds,
            formatting,
            color: Color::read(node + COLOR),
            secondary: Color::read(node + SECOND_COLOR),
            horizontal: *((node + HORIZONTAL) as *const i32),
            vertical: *((node + VERTICAL) as *const i32),
            orientation: *((node + GuiTextRenderer::ORIENTATION) as *const i32),
            transform: *((node + TRANSFORM) as *const [f32; 16]),
            border: *((node + BORDER) as *const Border),
            parent: ((node + GuiTextRenderer::PARENT_SIZE) as *const ParentSize).read(),
            effect: *((node + EFFECT) as *const i32),
        };
        // Both groups of stores end by replacing width and height. The
        // intermediate deltas have no readers. Reload after the font call.
        *((node + BOUNDS) as *mut Bounds) = bounds;
        packet.submit(font);
        if !super::current() {
            return true;
        }
        let height = *((node + GuiTextRenderer::HEIGHT) as *const i32);
        *((node + BOUNDS) as *mut Bounds) = Bounds {
            x: truncate(*((node + GuiTextRenderer::WORLD_TX) as *const f32)),
            y: truncate(height as f32 - *((node + GuiTextRenderer::WORLD_TY) as *const f32)),
            width: *((node + GuiTextRenderer::WIDTH) as *const i32),
            height,
        };
    }
    true
}

#[cfg(test)]
pub(super) mod tests;
