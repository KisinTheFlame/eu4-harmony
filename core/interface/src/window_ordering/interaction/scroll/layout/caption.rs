//! A composed button caption is rendered again when a hidden row returns.
//! Activation can draw an inline country flag even though no button listener
//! runs. Inspect the saved caption and its actual font before entering layout.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, objects::TextTexture, points::Point};
use eu4_harmony_core_render::drawing::caption_flag_ready;
use eu4_harmony_core_text::unicode::{caption_bytes, caption_font, plain_caption_ready};

const STYLE: usize = 0x1b0;
const BUTTON_STYLE: usize = 0x1d9d850;
const FRAMES: usize = 0x8c;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(TextTexture::CLASS, 0x60, 0x1550b30, "activate a button caption"),
        Point::method(TextTexture::CLASS, 0x68, 0x1550c90, "release a button caption"),
        Point::method(TextTexture::CLASS, 0x70, 0x1148230, "read caption visibility"),
        Point::method(TextTexture::CLASS, 0x168, 0x15ba180, "position a button caption"),
        Point::method(TextTexture::CLASS, 0x180, 0x1551810, "read caption dimensions per frame"),
        Point::method(TextTexture::CLASS, 0x1b0, 0x1550e90, "lay out a button caption"),
        Point::keep(0x1550bcb, "48 8b 03 4c 8b 90 b0 01 00 00 4c 8d 8b 50 02 00 00 4c 8d 83 30 02 00 00", "saved caption and font name")
            .uses(&[TextTexture::LABEL, TextTexture::FONT_NAME]),
        Point::keep(0x1550c26, "48 8b 93 70 02 00 00 48 8b cb 41 ff d2", "caption graphics context").uses(&[TextTexture::GRAPHICS]),
        Point::keep(0x15da2a9, "48 8d 05 a0 35 7c 00", "button caption style").uses(&[BUTTON_STYLE]),
        Point::keep(0x1550f87, "49 8b 84 24 b0 01 00 00 8b 88 8c 00 00 00", "caption sprite frame count").uses(&[STYLE, FRAMES]),
        Point::keep(0x15514f7, "41 0f b6 9c 24 dc 02 00 00", "caption formatting for composition").uses(&[TextTexture::FORMATTING]),
    ]
}

/// Fitting skips all three bytes after '@' without recording a cut in
/// them. Composition copies all three to the same word before wrapping.
/// Check every tag, even those the final width might truncate away.
fn supported(font: usize, label: &[u8], mut flag: impl FnMut([u8; 3]) -> Result<bool>) -> Result<bool> {
    let mut pieces = label.split(|&byte| byte == b'@');
    let plain = |text: &[u8]| text.is_empty() || plain_caption_ready(font, text);
    if label.is_empty() || !plain(pieces.next().unwrap()) {
        return Ok(false);
    }
    for piece in pieces {
        let Some((letters, tail)) = piece.split_first_chunk::<3>() else { return Ok(false) };
        if !letters.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') || !plain(tail) || !flag(*letters)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Native activation runs before the display scene, under its texture locks.
pub(super) fn ready(m: &Memory, node: usize) -> Result<bool> {
    let style = m.ptr(node + STYLE)?;
    let graphics = m.ptr(node + TextTexture::GRAPHICS)?;
    if style == 0 || m.ptr(style)? != m.at(BUTTON_STYLE) || m.i32(style + FRAMES)? <= 0 || graphics == 0 {
        return Ok(false);
    }
    let mut text = [0; 256];
    let Some(label) = caption_bytes(m, node + TextTexture::LABEL, &mut text)? else { return Ok(false) };
    let Some(font) = caption_font(m, graphics, node + TextTexture::FONT_NAME)? else { return Ok(false) };
    supported(font, label, |letters| Ok(m.u8(node + TextTexture::FORMATTING)? != 0 && caption_flag_ready(m, font, letters)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::{BitmapFont, GraphicsContext, TextureEntry, TextureManager},
        test_image::Object,
    };

    #[test]
    fn flags_are_exact_three_byte_keys_between_whole_plain_runs() {
        let known = |letters: [u8; 3]| Ok(matches!(&letters, b"ENG" | b"C00" | b"k_s"));
        for text in ["Pick", "@ENG", "@C00@ENG", "The @k_s (1)", "@ENGPick"] {
            assert!(supported(0, text.as_bytes(), known).unwrap(), "{text:?}");
        }
        for text in ["", "@", "@E", "@EN", "@E@ENG", "@EN@", "@ENG@", "@ENG@eng", "@ENG@BAD", "§Y@ENG", "@ENG£x£", "@ENG中"] {
            assert!(!supported(0, text.as_bytes(), known).unwrap(), "{text:?}");
        }
        assert!(!supported(0, b"@\x93AB", |_| Ok(true)).unwrap());
        assert!(!supported(0, b"@{1}", |_| Ok(true)).unwrap());
    }

    #[test]
    fn no_flag_is_admitted_without_an_input_frame() {
        let m = Memory { base: 0x140000000 };
        let methods = Object::new(0x78).u64(0x70, (m.base + 0x159ec30) as u64).u64(0x40, (m.base + 0x1596660) as u64);
        let wrapper = Object::new(8).u64(0, 1);
        let mut entry = [0; TextureEntry::SIZE / 8];
        entry[0] = wrapper.at() as u64;
        let manager = Object::new(24).vector(TextureManager::ENTRIES, &entry);
        let graphics = Object::new(GraphicsContext::TEXTURE_MANAGER + 8).points_to(GraphicsContext::TEXTURE_MANAGER, manager).i32(0xdc, 1);
        let font = Object::new(BitmapFont::PAGE_INDEX + 4)
            .u64(0, methods.at() as u64)
            .u64(BitmapFont::CONTEXT, graphics.at() as u64)
            .string(BitmapFont::NAME, "vic_18");
        let graphics = graphics.points_to(0xe0, Object::new(8).points_to(0, Object::new(16).points_to(0, font)));
        let style = Object::new(FRAMES + 4).u64(0, m.at(BUTTON_STYLE) as u64).i32(FRAMES, 1);
        let caption = |name, label| {
            Object::new(TextTexture::FORMATTING + 1)
                .u64(0, m.at(TextTexture::CLASS) as u64)
                .u8(TextTexture::FORMATTING, 1)
                .u64(STYLE, style.at() as u64)
                .u64(TextTexture::GRAPHICS, graphics.at() as u64)
                .string(TextTexture::FONT_NAME, name)
                .string(TextTexture::LABEL, label)
        };
        let node = caption("vic_18", "Pick");
        assert!(super::super::visual(&m, node.at()).unwrap());
        for text in ["@ENG", "My {x}", "£army£", "§Rred", "A\0@TAG", "Line\n2", "\\@", "$KEY$"] {
            assert!(!ready(&m, caption("vic_18", text).at()).unwrap(), "{text:?}");
        }
        assert!(!ready(&m, caption("missing", "Pick").at()).unwrap());
        style.set(FRAMES, &0i32.to_le_bytes());
        assert!(!ready(&m, node.at()).unwrap());
    }
}
