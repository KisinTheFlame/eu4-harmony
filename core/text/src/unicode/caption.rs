//! Read only the exact bitmap font selected by the graphics context.
//! Button captions and tooltip composition must agree on this lookup.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{game_string, memory::Memory, objects::BitmapFont, points::Point};

const BUCKET_COUNT: usize = 0xdc;
const BUCKETS: usize = 0xe0;
const NEXT: usize = 8;
const FIT: usize = 0x70;
const COMPOSE: usize = 0x40;
const FIT_BITMAP: usize = 0x159ec30;
const COMPOSE_BITMAP: usize = 0x1596660;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x155138d, "e8 2e a0 f8 ff", "look up the font before composing a caption"),
        Point::keep(
            0x14db410,
            "0f be 04 11 41 03 c0 44 6b c0 3d 48 ff c1 49 3b c9 7c ed 33 d2 41 8b c0 41 f7 b5 dc 00 00 00 49 8b 85 e0 00 00 00 48 8b 1c d0",
            "hash a font name and select its bucket",
        )
        .uses(&[BUCKET_COUNT, BUCKETS]),
        Point::keep(0x14db47f, "48 8b 5b 08 48 85 db 74 0b eb c6", "next font in a bucket").uses(&[NEXT]),
        Point::keep(0x15514c1, "4c 8b 50 70", "fit a caption to its bounds").uses(&[FIT]),
        Point::keep(0x15514cd, "c6 44 24 30 01", "always fit formatted text"),
        Point::keep(0x15514f3, "4c 8b 78 40", "compose a caption texture").uses(&[COMPOSE]),
        Point::keep(FIT_BITMAP, "48 8b c4 48 89 58 10 55 56 57 41 54 41 55", "bitmap font caption fitting"),
        Point::keep(COMPOSE_BITMAP, "48 89 5c 24 10 4c 89 4c 24 20 4c 89 44 24", "bitmap font caption composition"),
        Point::keep(0x1597fa6, "80 3c 01 40 0f 85 ef 00 00 00", "inline flag in a composed caption"),
        Point::keep(0x159ee2b, "80 3c 0a 40 75 43 8d 7a 03 49 8b 45 00 49 8b cd ff 90 f8 00 00 00", "fit a flag as a single unit"),
        Point::keep(0x159ee6f, "e9 67 03 00 00", "skip the flag before recording another cut position"),
        Point::keep(0x1596b80, "ff 90 f8 00 00 00", "measure the complete flag in a composed caption"),
        Point::keep(0x1597bff, "8b 97 70 09 00 00 48 8b 88 80 04 00 00 e8 ff c2 12 00", "bind the font page for composition").uses(&[BitmapFont::PAGE_INDEX]),
        Point::keep(0x1597e6a, "8b 97 70 09 00 00 48 8b 88 80 04 00 00 e8 94 c0 12 00", "restore the font page after flags").uses(&[BitmapFont::PAGE_INDEX]),
        Point::keep(0x16c3f51, "4c 8d 34 cd 00 00 00 00 4b 83 3c 06 00", "test the texture wrapper before a demand load"),
    ]
}

/// Native activation copies to the first NUL. Accept only a bounded,
/// terminated string whose full byte sequence agrees with its stored size.
pub fn caption_bytes<'a>(m: &Memory, string: usize, buffer: &'a mut [u8]) -> Result<Option<&'a [u8]>> {
    let size = m.u64(string + game_string::SIZE)? as usize;
    if size == 0 || size >= buffer.len() || size > m.u64(string + game_string::CAPACITY)? as usize {
        return Ok(None);
    }
    m.read_into(game_string::text_address(m, string)?, &mut buffer[..=size])?;
    Ok((buffer[size] == 0 && !buffer[..size].contains(&0)).then_some(&buffer[..size]))
}

/// Follow only the exact-match path of 0x14db3c0. A miss would report an
/// error and substitute a different font, which needs the full input path.
pub fn caption_font(m: &Memory, graphics: usize, font_name: usize) -> Result<Option<usize>> {
    let mut buffer = [0; 256];
    let Some(name) = caption_bytes(m, font_name, &mut buffer)? else { return Ok(None) };
    let count = m.u32(graphics + BUCKET_COUNT)?;
    let table = m.ptr(graphics + BUCKETS)?;
    if count == 0 || table == 0 {
        return Ok(None);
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
        if caption_bytes(m, font + BitmapFont::NAME, &mut [0; 256])? == Some(name) {
            let known = m.ptr(font + BitmapFont::CONTEXT)? == graphics
                && m.vslot(font, FIT)?.wrapping_sub(m.base) == FIT_BITMAP
                && m.vslot(font, COMPOSE)?.wrapping_sub(m.base) == COMPOSE_BITMAP
                && super::fill::font_page_ready(m, font);
            return Ok(known.then_some(font));
        }
        link = m.ptr(link + NEXT)?;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::{GraphicsContext, TextureEntry, TextureManager},
        test_image::Object,
    };

    #[test]
    fn exact_name_and_both_methods_are_required_even_for_collisions() {
        let m = Memory { base: 0x140000000 };
        let methods = Object::new(FIT + 8).u64(FIT, (m.base + FIT_BITMAP) as u64).u64(COMPOSE, (m.base + COMPOSE_BITMAP) as u64);
        let wrapper = Object::new(8).u64(0, 1);
        let mut entry = [0; TextureEntry::SIZE / 8];
        entry[0] = wrapper.at() as u64;
        let manager = Object::new(24).vector(TextureManager::ENTRIES, &entry);
        let graphics = Object::new(GraphicsContext::TEXTURE_MANAGER + 8).points_to(GraphicsContext::TEXTURE_MANAGER, manager).i32(BUCKET_COUNT, 1);
        let font = Object::new(BitmapFont::PAGE_INDEX + 4)
            .u64(0, methods.at() as u64)
            .u64(BitmapFont::CONTEXT, graphics.at() as u64)
            .string(BitmapFont::NAME, "vic_18");
        let chain = Object::new(16).points_to(0, Object::new(0x38).string(BitmapFont::NAME, "other")).points_to(NEXT, Object::new(16).u64(0, font.at() as u64));
        let graphics = graphics.points_to(BUCKETS, Object::new(8).points_to(0, chain));

        let lookup = |name| caption_font(&m, graphics.at(), Object::new(32).string(0, name).at()).unwrap();
        assert!(lookup("vic_18").is_some());
        assert_eq!(lookup("vic_18\0"), None);
        assert_eq!(lookup("vic_1"), None);
        assert_eq!(lookup("VIC_18"), None);
        for (slot, method) in [(FIT, FIT_BITMAP), (COMPOSE, COMPOSE_BITMAP)] {
            methods.set(slot, &0usize.to_le_bytes());
            assert_eq!(lookup("vic_18"), None);
            methods.set(slot, &(m.base + method).to_le_bytes());
        }
        wrapper.set(0, &0u64.to_le_bytes());
        assert_eq!(lookup("vic_18"), None);
        wrapper.set(0, &1u64.to_le_bytes());
        font.set(BitmapFont::PAGE_INDEX, &(-1i32).to_le_bytes());
        assert_eq!(lookup("vic_18"), None);
        font.set(BitmapFont::PAGE_INDEX, &0i32.to_le_bytes());
        font.set(BitmapFont::CONTEXT, &0usize.to_le_bytes());
        assert_eq!(lookup("vic_18"), None);
    }
}
