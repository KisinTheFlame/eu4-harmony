//! A text box hands its values to the font. Keep the four font calls
//! together: the font owns mutable colors and a 40-slot vertex cache, and
//! even a hit can move buffers between slots or load a texture page.
use super::{DRAW, STATE, TEXT_RENDERER, TIME, TRANSFORM, ZERO};
use eu4_harmony_core_native::{
    game_string, game_text,
    memory::Memory,
    objects::{gui::text_renderer as node, BitmapFont},
    points::Point,
};

const GAME_FONT: usize = 0x1d57170;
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
        Point::keep(0x10b2a84, "48 8d 05 e5 46 ca 00 48 89 03", "game font class").uses(&[GAME_FONT]),
        Point::keep(0x15944c9, "48 8d 05 50 4c 80 00 48 89 01", "bitmap font class").uses(&[BitmapFont::CLASS]),
        Point::keep(0x15f3f36, "66 0f 6e 81 24 02 00 00 49 8b f1 0f 5b c0 4c 8b f2 49 8b e8 48 8d 97 d0 01 00 00 f3 0f 58 81 74 02 00 00 f3 44 0f 2c d0", "text box scroll offset and primary color")
            .uses(&[node::POS + 4, COLOR, OFFSET_Y]),
        Point::keep(0x15f3f67, "44 8b 89 20 02 00 00 44 89 91 64 02 00 00", "text box local coordinates").uses(&[node::POS, BOUNDS + 4]),
        Point::keep(0x15f3f84, "44 89 89 60 02 00 00 8b 81 38 02 00 00 89 81 68 02 00 00 8b 81 3c 02 00 00 89 81 6c 02 00 00", "text box draw bounds")
            .uses(&[BOUNDS, node::WIDTH, node::HEIGHT, BOUNDS + 8, BOUNDS + 12]),
        Point::keep(0x15f3fa3, "48 8b 89 58 02 00 00 48 8b 01 ff 90 88 00 00 00 48 8b 8f 58 02 00 00 48 8d 97 f8 01 00 00 48 8b 01 ff 90 90 00 00 00 80 bf 78 02 00 00 00 0f 84 6d 01 00 00", "font colors and optional inner scissor")
            .uses(&[FONT, PRIMARY, SECOND_COLOR, SECONDARY, INNER_CLIP]),
        Point::keep(0x15f4144, "0f b6 87 80 02 00 00 4c 8d 87 4c 02 00 00 48 8b 8f 58 02 00 00 48 8d 97 b0 01 00 00 0f 10 87 60 02 00 00 44 8b 8f 48 02 00 00 88 44 24 50 8b 87 7c 02 00 00 4c 8b 11 89 44 24 48", "font text, bounds, alignment and effect")
            .uses(&[FORMATTING, node::PARENT_SIZE, FONT, TEXT, BOUNDS, VERTICAL, EFFECT]),
        Point::keep(0x15f417f, "48 8b 87 30 02 00 00 4c 89 44 24 40 44 8b 87 44 02 00 00 48 89 44 24 38 48 8d 44 24 60 48 89 44 24 30 8b 87 40 02 00 00 48 89 74 24 28 89 44 24 20 0f 29 44 24 60 41 ff 52 50", "font border, orientation, transform and draw")
            .uses(&[BORDER, HORIZONTAL, node::ORIENTATION, DRAW_TEXT]),
        Point::keep(0x15f41d2, "48 8b 8f 58 02 00 00 48 8b 01 ff 90 a0 00 00 00 f3 0f 2c 4e 30", "restore font and read world x").uses(&[RESTORE, 0x30]),
        Point::keep(0x15f41fd, "89 8f 60 02 00 00 8b 8f 3c 02 00 00 66 0f 6e c1 0f 5b c0 f3 0f 5c 46 34 89 8f 6c 02 00 00 f3 0f 2c c0 89 87 64 02 00 00 8b 87 38 02 00 00 89 87 68 02 00 00", "restore text box bounds from the transform")
            .uses(&[BOUNDS, node::HEIGHT, 0x34, BOUNDS + 12, BOUNDS + 4, node::WIDTH, BOUNDS + 8]),
        Point::keep(0x159bacc, "41 8b 40 08 41 89 41 70 41 0f 10 40 10 41 0f 11 41 78 41 0f b6 40 20 41 88 81 88 00 00 00 c3", "primary font color fields").uses(&[8, 0x10, 0x20]),
        Point::keep(0x159baf0, "8b 42 08 89 81 c0 00 00 00 0f 10 42 10 0f 11 81 c8 00 00 00 0f b6 42 20 88 81 d8 00 00 00 c3", "secondary font color fields").uses(&[8, 0x10, 0x20]),
    ];
    for class in [GAME_FONT, BitmapFont::CLASS] {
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

pub(super) struct Packet {
    font: usize,
    color: Color,
    secondary: Color,
    text: [usize; game_string::OBJECT / 8],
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

impl Packet {
    pub(super) fn submit(&self) {
        type Set = unsafe extern "C" fn(usize, *const Color);
        type Draw = unsafe extern "C" fn(usize, *const usize, i32, i32, i32, *const f32, *const Bounds, Border, *const ParentSize, i32, u8);
        unsafe {
            let table = *(self.font as *const usize);
            let primary = *((table + PRIMARY) as *const Set);
            let secondary = *((table + SECONDARY) as *const Set);
            let draw = *((table + DRAW_TEXT) as *const Draw);
            let restore = *((table + RESTORE) as *const unsafe extern "C" fn(usize));
            primary(self.font, &self.color);
            secondary(self.font, &self.secondary);
            draw(
                self.font,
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
            );
            restore(self.font);
        }
    }
}

pub(super) enum Rejection {
    Clip,
    Font,
    Length,
    Format,
}

#[derive(Default)]
pub(super) struct Fallbacks {
    pub clip: usize,
    pub font: usize,
    pub length: usize,
    pub format: usize,
}

impl Fallbacks {
    pub(super) fn record(&mut self, reason: Rejection) {
        match reason {
            Rejection::Clip => self.clip += 1,
            Rejection::Font => self.font += 1,
            Rejection::Length => self.length += 1,
            Rejection::Format => self.format += 1,
        }
    }
}

fn truncate(value: f32) -> i32 {
    use std::arch::x86_64::{_mm_cvttss_si32, _mm_set_ss};
    unsafe { _mm_cvttss_si32(_mm_set_ss(value)) }
}

pub(super) fn draw(m: &Memory, node: usize, submit: impl FnOnce(Packet)) -> Result<(), Rejection> {
    // As in 0x15f3f20 the current list entry remains live through the
    // synchronous font call. Reject before changing the node or the font.
    unsafe {
        if *((node + INNER_CLIP) as *const u8) != 0 {
            return Err(Rejection::Clip);
        }
        let font = *((node + FONT) as *const usize);
        if font == 0 || !matches!((*(font as *const usize)).wrapping_sub(m.base), GAME_FONT | BitmapFont::CLASS) {
            return Err(Rejection::Font);
        }
        let bytes = game_string::text((node + TEXT) as *const u8);
        if bytes.is_empty() || bytes.len() > game_string::INLINE {
            return Err(Rejection::Length);
        }
        let formatting = *((node + FORMATTING) as *const u8);
        // Both main-text loops advance by whole game characters. A UTF-8
        // continuation byte can have the same value as a formatting code.
        if formatting != 0 && game_text::chars(bytes).any(|(_, range)| matches!(bytes[range.start], b'@' | b'$' | b'{' | 0xa3 | 0xa4 | 0xa7)) {
            return Err(Rejection::Format);
        }
        let mut text = game_string::empty();
        game_string::set_inline(text.as_mut_ptr().cast(), bytes);
        let width = *((node + node::WIDTH) as *const i32);
        let height = *((node + node::HEIGHT) as *const i32);
        let bounds = Bounds {
            x: *((node + node::POS) as *const i32),
            y: truncate(*((node + node::POS + 4) as *const i32) as f32 + *((node + OFFSET_Y) as *const f32)),
            width,
            height,
        };
        let packet = Packet {
            font,
            text,
            bounds,
            formatting,
            color: Color::read(node + COLOR),
            secondary: Color::read(node + SECOND_COLOR),
            horizontal: *((node + HORIZONTAL) as *const i32),
            vertical: *((node + VERTICAL) as *const i32),
            orientation: *((node + node::ORIENTATION) as *const i32),
            transform: *((node + TRANSFORM) as *const [f32; 16]),
            border: *((node + BORDER) as *const Border),
            parent: ((node + node::PARENT_SIZE) as *const ParentSize).read(),
            effect: *((node + EFFECT) as *const i32),
        };
        // Both groups of stores end by replacing width and height. The
        // intermediate deltas have no readers. Reload after the font call.
        *((node + BOUNDS) as *mut Bounds) = bounds;
        submit(packet);
        let height = *((node + node::HEIGHT) as *const i32);
        *((node + BOUNDS) as *mut Bounds) = Bounds {
            x: truncate(*((node + node::WORLD_TX) as *const f32)),
            y: truncate(height as f32 - *((node + node::WORLD_TY) as *const f32)),
            width: *((node + node::WIDTH) as *const i32),
            height,
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{tests::declared, Batch, Packet as DrawPacket, Rect, Target, CLIPPED, CLIP_STATE, HEIGHT, SCISSOR, SET_RASTERIZER, SET_SCISSOR, WIDTH};
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn a_short_heap_string_and_both_colors_reach_the_font_by_value_between_the_two_stores() {
        #[derive(Debug, PartialEq)]
        enum Call {
            Rasterizer(usize, [i32; 4]),
            Scissor(Rect, [i32; 4]),
            Primary(u32, [u32; 4], u8),
            Secondary(u32, [u32; 4], u8),
            Text(Vec<u8>, [i32; 3], f32, [i32; 4], u64, [i32; 2], i32, u8),
            Restore,
        }
        thread_local! {
            static CALLS: std::cell::RefCell<Vec<Call>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        extern "C" fn rasterizer(node: usize, state: usize) {
            CALLS.with_borrow_mut(|calls| calls.push(Call::Rasterizer(state, unsafe { *((node + BOUNDS) as *const [i32; 4]) })));
        }
        extern "C" fn scissor(node: usize, rect: *const Rect) {
            CALLS.with_borrow_mut(|calls| unsafe { calls.push(Call::Scissor(*rect, *((node + BOUNDS) as *const [i32; 4]))) });
        }
        extern "C" fn primary(_: usize, color: *const Color) {
            let color = color as usize;
            CALLS.with_borrow_mut(|calls| unsafe {
                calls.push(Call::Primary(*((color + 8) as *const u32), *((color + 16) as *const [u32; 4]), *((color + 32) as *const u8)));
            });
        }
        extern "C" fn secondary(_: usize, color: *const Color) {
            let color = color as usize;
            CALLS.with_borrow_mut(|calls| unsafe {
                calls.push(Call::Secondary(*((color + 8) as *const u32), *((color + 16) as *const [u32; 4]), *((color + 32) as *const u8)));
            });
        }
        extern "C" fn text(
            _: usize,
            bytes: *const usize,
            h: i32,
            v: i32,
            o: i32,
            matrix: *const f32,
            bounds: *const Bounds,
            border: Border,
            parent: *const ParentSize,
            effect: i32,
            formatting: u8,
        ) {
            CALLS.with_borrow_mut(|calls| unsafe {
                let raw_border = (&raw const border).cast::<u64>().read_unaligned();
                calls.push(Call::Text(
                    game_string::text(bytes.cast()).to_vec(),
                    [h, v, o],
                    *matrix.add(12),
                    *bounds.cast(),
                    raw_border,
                    *parent.cast(),
                    effect,
                    formatting,
                ));
            });
        }
        extern "C" fn restore(_: usize) {
            CALLS.with_borrow_mut(|calls| calls.push(Call::Restore));
        }
        eu4_harmony_core_native::points::register_checked(&declared());
        let image = Image::new();
        image
            .u64(SET_RASTERIZER, rasterizer as *const () as u64)
            .u64(SET_SCISSOR, scissor as *const () as u64)
            .u64(GAME_FONT + PRIMARY, primary as *const () as u64)
            .u64(GAME_FONT + SECONDARY, secondary as *const () as u64)
            .u64(GAME_FONT + DRAW_TEXT, text as *const () as u64)
            .u64(GAME_FONT + RESTORE, restore as *const () as u64);
        let m = image.memory();
        let font = Object::new(8).u64(0, (m.base + GAME_FONT) as u64);
        let bytes = Object::new(32);
        bytes.set(0, b"123456789012345");
        let node = Object::new(0x288)
            .u64(0, (m.base + TEXT_RENDERER) as u64)
            .u8(CLIPPED, 1)
            .i32(SCISSOR, -1)
            .i32(SCISSOR + 4, 120 | (200 << 16))
            .u64(FONT, font.at() as u64)
            .u64(TEXT, bytes.at() as u64)
            .u64(TEXT + game_string::SIZE, 15)
            .u64(TEXT + game_string::CAPACITY, 31)
            .u32(COLOR + 8, 3)
            .u32(COLOR + 0x10, 4)
            .u8(COLOR + 0x20, 5)
            .u32(SECOND_COLOR + 8, 6)
            .u32(SECOND_COLOR + 0x1c, 7)
            .u8(SECOND_COLOR + 0x20, 8)
            .i32(node::POS, -5)
            .i32(node::POS + 4, -12)
            .u32(OFFSET_Y, 0.25f32.to_bits())
            .i32(node::WIDTH, 100)
            .i32(node::HEIGHT, 40)
            .u32(node::WORLD_TX, 23.5f32.to_bits())
            .u32(node::WORLD_TY, 41.75f32.to_bits())
            .i32(HORIZONTAL, 2)
            .i32(VERTICAL, 1)
            .i32(node::ORIENTATION, 7)
            .i32(node::PARENT_SIZE, 640)
            .i32(node::PARENT_SIZE + 4, 480)
            .i32(BORDER, 9)
            .i32(BORDER + 4, 10)
            .i32(EFFECT, -1)
            .u8(FORMATTING, 1);
        let bounds = || unsafe { *((node.at() + BOUNDS) as *const [i32; 4]) };
        let graphics = Object::new(WIDTH + 8).i32(WIDTH, 640).i32(HEIGHT, 480).u64(CLIP_STATE, 1);
        let target = Target { graphics: graphics.at(), context: node.at() };
        let list = Object::new(24).vector(0, &[node.at() as u64]);
        let counts = Batch::dispatch(m, &target, list.at(), 1, |command| {
            let DrawPacket::DirectText(packet) = &command.packet else { panic!("wrong command") };
            assert!(command.clip.is_none());
            assert_eq!(bounds(), [-5, -11, 100, 40]);
            bytes.set(0, b"X");
            node.set(COLOR, &[0; 80]);
            node.set(node::WORLD_TX, &31.5f32.to_le_bytes());
            node.set(node::PARENT_SIZE, &[0; 8]);
            packet.submit();
        });
        assert_eq!(counts.direct_text, 1);
        assert_eq!(bounds(), [31, -1, 100, 40]);
        assert_eq!(
            CALLS.take(),
            [
                Call::Rasterizer(1, [0; 4]),
                Call::Scissor(Rect { left: 0, top: 0, right: 120, bottom: 200 }, [0; 4]),
                Call::Primary(3, [4, 0, 0, 0], 5),
                Call::Secondary(6, [0, 0, 0, 7], 8),
                Call::Text(b"123456789012345".to_vec(), [2, 1, 7], 23.5, [-5, -11, 100, 40], (10 << 32) | 9, [640, 480], -1, 1),
                Call::Restore,
                Call::Rasterizer(0, [31, -1, 100, 40]),
            ]
        );

        node.set(TEXT + game_string::SIZE, &16u64.to_le_bytes());
        assert!(matches!(draw(m, node.at(), |_| panic!("long text")), Err(Rejection::Length)));
        node.set(TEXT + game_string::SIZE, &4u64.to_le_bytes());
        bytes.set(0, "大1".as_bytes());
        assert!(draw(m, node.at(), |_| {}).is_ok());
        for marker in [b'@', b'$', b'{', 0xa3, 0xa4, 0xa7] {
            bytes.set(3, &[marker]);
            assert!(matches!(draw(m, node.at(), |_| panic!("formatted text")), Err(Rejection::Format)));
        }
        node.set(FORMATTING, &[0]);
        assert!(draw(m, node.at(), |_| {}).is_ok());
    }
}
