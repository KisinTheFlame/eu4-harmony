//! A composed button caption is rendered again when a hidden row returns.
//! Activation can draw an inline country flag even though no button listener
//! runs. Inspect the saved caption and its actual font before entering layout.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{BitmapFont, TextTexture},
    points::Point,
};
use eu4_harmony_core_text::unicode::plain_caption_ready;

const STYLE: usize = 0x1b0;
const BUTTON_STYLE: usize = 0x1d9d850;
const FRAMES: usize = 0x8c;
const LABEL: usize = 0x230;
const FONT_NAME: usize = 0x250;
const GRAPHICS: usize = 0x270;
const BUCKET_COUNT: usize = 0xdc;
const BUCKETS: usize = 0xe0;
const NEXT: usize = 8;
const FIT: usize = 0x70;
const COMPOSE: usize = 0x40;
const FIT_BITMAP: usize = 0x159ec30;
const COMPOSE_BITMAP: usize = 0x1596660;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(TextTexture::CLASS, 0x60, 0x1550b30, "activate a button caption"),
        Point::method(TextTexture::CLASS, 0x68, 0x1550c90, "release a button caption"),
        Point::method(TextTexture::CLASS, 0x70, 0x1148230, "read caption visibility"),
        Point::method(TextTexture::CLASS, 0x168, 0x15ba180, "position a button caption"),
        Point::method(TextTexture::CLASS, 0x180, 0x1551810, "read caption dimensions per frame"),
        Point::method(TextTexture::CLASS, 0x1b0, 0x1550e90, "lay out a button caption"),
        Point::keep(0x1550bcb, "48 8b 03 4c 8b 90 b0 01 00 00 4c 8d 8b 50 02 00 00 4c 8d 83 30 02 00 00", "saved caption and font name")
            .uses(&[LABEL, FONT_NAME]),
        Point::keep(0x1550c26, "48 8b 93 70 02 00 00 48 8b cb 41 ff d2", "caption graphics context").uses(&[GRAPHICS]),
        Point::keep(0x15da2a9, "48 8d 05 a0 35 7c 00", "button caption style").uses(&[BUTTON_STYLE]),
        Point::keep(0x1550f87, "49 8b 84 24 b0 01 00 00 8b 88 8c 00 00 00", "caption sprite frame count").uses(&[STYLE, FRAMES]),
        Point::keep(0x155138d, "e8 2e a0 f8 ff", "look up the font before composing a caption"),
        Point::keep(
            0x14db410,
            "0f be 04 11 41 03 c0 44 6b c0 3d 48 ff c1 49 3b c9 7c ed 33 d2 41 8b c0 41 f7 b5 dc 00 00 00 49 8b 85 e0 00 00 00 48 8b 1c d0",
            "hash a font name and select its bucket",
        )
        .uses(&[BUCKET_COUNT, BUCKETS]),
        Point::keep(0x14db47f, "48 8b 5b 08 48 85 db 74 0b eb c6", "next font in a bucket").uses(&[NEXT]),
        Point::keep(0x15514c1, "4c 8b 50 70", "fit a caption to its bounds").uses(&[FIT]),
        Point::keep(0x15514f3, "4c 8b 78 40", "compose a caption texture").uses(&[COMPOSE]),
        Point::keep(FIT_BITMAP, "48 8b c4 48 89 58 10 55 56 57 41 54 41 55", "bitmap font caption fitting"),
        Point::keep(COMPOSE_BITMAP, "48 89 5c 24 10 4c 89 4c 24 20 4c 89 44 24", "bitmap font caption composition"),
        Point::keep(0x1597fa6, "80 3c 01 40 0f 85 ef 00 00 00", "inline flag in a composed caption"),
    ]
}

// Native activation copies to the first NUL. Accept only a bounded,
// terminated string whose full byte sequence agrees with its stored size.
fn read<'a>(m: &Memory, string: usize, buffer: &'a mut [u8]) -> Result<Option<&'a [u8]>> {
    let size = m.u64(string + game_string::SIZE)? as usize;
    if size == 0 || size >= buffer.len() || size > m.u64(string + game_string::CAPACITY)? as usize {
        return Ok(None);
    }
    m.read_into(game_string::text_address(m, string)?, &mut buffer[..=size])?;
    Ok((buffer[size] == 0 && !buffer[..size].contains(&0)).then_some(&buffer[..size]))
}

/// Follow only the exact-match path of 0x14db3c0. A miss would report an
/// error and substitute a different font, which needs the full input path.
fn known_font(m: &Memory, graphics: usize, name: &[u8], label: &[u8]) -> Result<bool> {
    let count = m.u32(graphics + BUCKET_COUNT)?;
    let table = m.ptr(graphics + BUCKETS)?;
    if count == 0 || table == 0 {
        return Ok(false);
    }
    let hash = name.iter().fold(0u32, |hash, &b| hash.wrapping_add_signed(i32::from(b as i8)).wrapping_mul(61));
    let mut link = m.ptr(table + (hash % count) as usize * 8)?;
    for _ in 0..64 {
        if link == 0 {
            break;
        }
        let font = m.ptr(link)?;
        if font == 0 {
            break;
        }
        if read(m, font + BitmapFont::NAME, &mut [0; 256])? == Some(name) {
            return Ok(m.vslot(font, FIT)? == m.at(FIT_BITMAP) && m.vslot(font, COMPOSE)? == m.at(COMPOSE_BITMAP) && plain_caption_ready(font, label));
        }
        link = m.ptr(link + NEXT)?;
    }
    Ok(false)
}

/// Fitting may shorten a plain caption and add dots. Neither step can
/// introduce formatting, escapes, inline graphics or a country lookup.
/// Native activation runs before the display scene, under its texture locks.
pub(super) fn plain(m: &Memory, node: usize) -> Result<bool> {
    let style = m.ptr(node + STYLE)?;
    let graphics = m.ptr(node + GRAPHICS)?;
    if style == 0 || m.ptr(style)? != m.at(BUTTON_STYLE) || m.i32(style + FRAMES)? <= 0 || graphics == 0 {
        return Ok(false);
    }
    let mut text = [0; 256];
    let mut name = [0; 256];
    let Some(label) = read(m, node + LABEL, &mut text)? else { return Ok(false) };
    let Some(font) = read(m, node + FONT_NAME, &mut name)? else { return Ok(false) };
    known_font(m, graphics, font, label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn only_known_plain_captions_can_be_rebuilt_by_row_activation() {
        let m = Memory { base: 0x140000000 };
        let methods = Object::new(FIT + 8).u64(FIT, m.at(FIT_BITMAP) as u64).u64(COMPOSE, m.at(COMPOSE_BITMAP) as u64);
        let font = Object::new(0x38).u64(0, methods.at() as u64).string(BitmapFont::NAME, "vic_18");
        let chain = Object::new(16).points_to(0, Object::new(0x38).string(BitmapFont::NAME, "other")).points_to(NEXT, Object::new(16).points_to(0, font));
        let graphics = Object::new(BUCKETS + 8).i32(BUCKET_COUNT, 1).points_to(BUCKETS, Object::new(8).points_to(0, chain));
        let style = Object::new(FRAMES + 4).u64(0, m.at(BUTTON_STYLE) as u64).i32(FRAMES, 1);
        let caption = |name, label| {
            Object::new(GRAPHICS + 8)
                .u64(0, m.at(TextTexture::CLASS) as u64)
                .u64(STYLE, style.at() as u64)
                .u64(GRAPHICS, graphics.at() as u64)
                .string(FONT_NAME, name)
                .string(LABEL, label)
        };
        let node = caption("vic_18", "Pick");
        assert!(super::super::visual(&m, node.at()).unwrap());
        for text in ["@ENG", "My {x}", "£army£", "§Rred", "A\0@TAG", "Line\n2", "\\@", "$KEY$"] {
            assert!(!plain(&m, caption("vic_18", text).at()).unwrap(), "{text:?}");
        }
        assert!(!plain(&m, caption("missing", "Pick").at()).unwrap());
        for (slot, method) in [(FIT, FIT_BITMAP), (COMPOSE, COMPOSE_BITMAP)] {
            methods.set(slot, &0usize.to_le_bytes());
            assert!(!plain(&m, node.at()).unwrap());
            methods.set(slot, &m.at(method).to_le_bytes());
        }
        style.set(FRAMES, &0i32.to_le_bytes());
        assert!(!plain(&m, node.at()).unwrap());
    }
}
