//! Both direct text and text composed into a texture reach 0x109a330.
//! Keep the font's lazy initialization, layout, atlas access, D3D9 calls,
//! emblem pass and state restoration. RSI holds the original packed tag
//! instead of a country pointer until the last shader decision. A retained
//! button texture keeps its old pixels until the game itself recomposes it.
use super::{
    capture::{Inline, Pattern, Values},
    draw_values as active,
};
#[cfg(feature = "dev")]
use super::{note, Use};
use crate::drawing::resources::texture_ready;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::mid_hook::MidContext;
use eu4_harmony_core_native::objects::{
    campaign::{globals::COUNTRY_MANAGER, Tag},
    CountryManager,
};
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::{
    containers,
    layout::{StructVec, ValVec},
    memory::Memory,
    objects::BitmapFont,
};

const TAG: usize = 0x50;
const TEXTURE: usize = 0x74;
const EMBLEM: usize = 0x78;
const COLORS: usize = 0x60;
const GRAPHICS: usize = 0x48;
const COMPOSED_RETURN: usize = 0x1598082;
const DIRECT_RETURN: usize = 0x159a38e;
const INITIALIZED: usize = 0x3d80;
const FLAG_GRAPHICS: usize = 0x3d50;
const FLAG_INDICES: usize = 0x32640;
const FLAG_PAGES: usize = 0x32628;
const FLAGS_PER_PAGE: usize = 0x32668;
const UV_ROWS: usize = 8;
const UV_WIDTH: usize = 0x20;
const UV_HEIGHT: usize = 0x24;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(BitmapFont::GAME_CLASS, 0xc8, 0x109a330, "draw an inline flag"),
        Point::method(BitmapFont::GAME_CLASS, 0xf8, 0x109aff0, "measure an inline flag"),
        Point::keep(0x109aff0, "b8 12 00 00 00 c3", "fixed inline flag width"),
        Point::keep(0x109a38f, "80 b9 80 3d 00 00 00 75 05 e8 d3 fb ff ff", "lazy inline flag initialization").uses(&[INITIALIZED]),
        Point::keep(0x159803d, "48 8b 07 4c 8b 90 c8 00 00 00", "composed flag font method"),
        Point::keep(0x1598073, "4c 8d 44 24 70 48 8b 55 f8 48 8b cf 41 ff d2", "draw the three-byte flag in a caption"),
        Point::keep(COMPOSED_RETURN, "48 8b 07 48 8b cf ff 90 f8 00 00 00", "return from a composed text flag"),
        Point::keep(DIRECT_RETURN, "49 8b 46 48", "return from a direct text flag"),
        Point::mid_hook(0x109a3b7, "48 8b 05 12 35 2a 01", "resolve three-byte inline flag after font initialization", &LOOKUP).uses(&[COUNTRY_MANAGER]),
        Point::keep(0x109acfd, "4c 8d 9c 24 80 02 00 00", "return before constructing the inline flag color vector"),
        Point::keep(0x109a3be, "48 85 c0 75 19", "native country manager check"),
        Point::keep(
            0x109a3e2,
            "48 8d 54 24 50 48 8b c8 e8 31 bd 1e ff 48 8b 15 da 34 2a 01 48 8b 44 24 50 48 c1 e8 20 48 0f bf c8 48 8b 82 18 01 00 00 48 8b 34 c8",
            "inline country tag and slot",
        )
        .uses(&[TAG, CountryManager::LIST]),
        Point::keep(0x109a50b, "66 0f 6f 05 2d 83 d2 00 f3 0f 7f 45 b0", "initialize the font's flag texture information"),
        Point::mid_hook(0x109a56d, "45 84 f6 0f 84 66 01 00 00", "use the prepared custom flag colors", &COLORS_FOR_TEXT),
        Point::keep(0x109a576, "45 84 ff 74 1f", "native custom inline flag"),
        Point::keep(0x109a66f, "0f 10 40 10 0f 11 44 24 40 0f 11 45 60", "first flag color").uses(&[COLORS]),
        Point::keep(0x109a694, "0f 11 45 70 ba 02 00 00 00 48 8d 4c 24 60", "second flag color").uses(&[COLORS + 16]),
        Point::keep(0x109a6b7, "0f 11 85 80 00 00 00 0f 11 54 24 40", "third flag color").uses(&[COLORS + 32]),
        Point::keep(0x109a6c3, "4c 8d 45 a8 8b 54 24 74 48 8b 0d 36 32 2a 01 e8 19 8b 3b ff", "resolve the custom flag texture at draw time").uses(&[TEXTURE]),
        Point::keep(0x109ac9c, "8b 44 24 78 89 44 24 28", "select the emblem for the extra pass").uses(&[EMBLEM]),
        Point::keep(0x109a6dc, "49 8b 9c 24 50 3d 00 00 48 8b 83 40 26 03 00 46 8b 14 a8 44 8b 83 68 26 03 00", "resolve the ordinary flag in the font atlas")
            .uses(&[FLAG_GRAPHICS, FLAG_INDICES, FLAGS_PER_PAGE]),
        Point::keep(0x10b2879, "48 89 83 40 26 03 00 48 89 83 48 26 03 00", "initialize the flag index vector").uses(&[FLAG_INDICES, FLAG_INDICES + 8]),
        Point::keep(0x10b2c5f, "49 8b 85 30 26 03 00 49 2b 85 28 26 03 00", "count the flag atlas pages").uses(&[FLAG_PAGES, FLAG_PAGES + 8]),
        Point::keep(0x109a713, "4c 8b 4a 08 4d 8b 41 08 4d 2b 01 49 c1 f8 03", "measure the first row of flag coordinates").uses(&[UV_ROWS]),
        Point::keep(0x109a722, "41 8b c2 99 41 f7 f8 8b c8 41 8b c2 99 41 f7 f8 48 8d 04 49 49 8b 04 c1 48 8b 04 d0", "select the flag coordinate pair"),
        Point::keep(0x109a761, "8b 51 20 8b 41 24", "read flag grid dimensions").uses(&[UV_WIDTH, UV_HEIGHT]),
        Point::keep(0x10c5f06, "48 8d 4e 08 e8 d1 ca 09 ff ba 28 00 00 00", "release the coordinate rows before the atlas page").uses(&[UV_ROWS]),
        Point::keep(0x1629fa, "48 8b 71 08 48 3b de", "end of coordinate rows in a page"),
        Point::keep(0x109a78a, "f7 bb 68 26 03 00 8b c8 48 8b 83 28 26 03 00 48 8b 04 c8 48 8b 08 48 89 4d a8", "read the flag page texture")
            .uses(&[FLAGS_PER_PAGE, FLAG_PAGES]),
        Point::mid_hook(0x109a9b6, "4d 8b 54 24 48", "choose the custom inline flag shader", &SHADER).uses(&[GRAPHICS]),
        Point::keep(0x109a9bb, "48 8b ce e8 cd b3 2d ff", "native inline flag shader predicate"),
        Point::keep(0x109a9c3, "84 c0 48 63 05 98 56 2a 01 75 07", "select the original shader index"),
        Point::mid_hook_after_call(0x109aa09, "80 7c 24 56 00 74 40", "use the original tag kind for the last flag color", &TINT).uses(&[TAG + 6]),
        Point::keep(0x109aa10, "48 8b ce e8 78 b3 2d ff 84 c0 74 59", "native colonial flag predicate"),
        Point::keep(0x109aa50, "45 84 f6 75 20", "native ordinary flag color"),
        Point::keep(0x109aa75, "41 b9 ff ff ff ff 48 8b b5 e8 01 00 00", "upload the flag constants"),
    ]
}

/// The base bitmap font has the same fit and compose slots but does not
/// dispatch flags to our hook. Require the game's font, past initialization,
/// and the actual atlas page selected by the published country slot.
pub(super) fn ready(m: &Memory, font: usize, atlas: usize) -> Result<bool> {
    if m.ptr(font)?.wrapping_sub(m.base) != BitmapFont::GAME_CLASS || m.u8(font + INITIALIZED)? != 1 {
        return Ok(false);
    }
    let graphics = m.ptr(font + FLAG_GRAPHICS)?;
    if graphics == 0 || graphics != m.ptr(font + BitmapFont::CONTEXT)? {
        return Ok(false);
    }
    let Some(cell) = atlas_cell(m, graphics, atlas)? else { return Ok(false) };
    // The sampler binds the first word of the page wrapper. It can be
    // null even with a complete coordinate grid.
    texture_ready(m, cell.page)
}

pub(super) struct AtlasCell {
    pub(super) page: usize,
    pub(super) number: usize,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) uv: u64,
}

pub(super) fn atlas_cell(m: &Memory, graphics: usize, atlas: usize) -> Result<Option<AtlasCell>> {
    let indices = ValVec::<i32>::from_addr(graphics + FLAG_INDICES).unwrap();
    let Some(index) = indices.get(m, atlas, containers::MOST)? else { return Ok(None) };
    let per_page = m.i32(graphics + FLAGS_PER_PAGE)?;
    if index < 0 || per_page <= 0 {
        return Ok(None);
    }
    let pages = ValVec::<usize>::from_addr(graphics + FLAG_PAGES).unwrap();
    let number = (index / per_page) as usize;
    let Some(page) = pages.get(m, number, containers::MOST)?.filter(|&p| p != 0) else { return Ok(None) };
    let width = m.i32(page + UV_WIDTH)?;
    let height = m.i32(page + UV_HEIGHT)?;
    if width <= 0 || height <= 0 {
        return Ok(None);
    }
    // The game divides by the first row's length before reading the
    // selected row, which may be shorter on the last page.
    let rows = StructVec::<ValVec<u64>>::from_addr(page + UV_ROWS).unwrap();
    let Some(first) = rows.get(m, 0, containers::MOST)? else { return Ok(None) };
    let columns = first.len(m, containers::MOST)?;
    if columns == 0 {
        return Ok(None);
    }
    let slot = (index % per_page) as usize;
    let Some(row) = rows.get(m, slot / columns, containers::MOST)? else { return Ok(None) };
    Ok(row.get(m, slot % columns, containers::MOST)?.map(|uv| AtlasCell { page, number, width, height, uv }))
}

fn captured_flag<'a>(frame: &'a Values, letters: [u8; 3], m: &Memory, font: usize) -> Option<Inline<'a>> {
    let mut flag = frame.inline(frame.find_tag(letters)?);
    if flag.pattern.is_none() && ready(m, font, flag.atlas) != Ok(true) {
        if flag.atlas == 0 || ready(m, font, 0) != Ok(true) {
            return None;
        }
        flag.atlas = 0;
    }
    Some(flag)
}

mid_hook! {
    LOOKUP(ctx) -> Native = 0x109a3be, Captured = 0x109a50b, Skip = 0x109acfd => {
        if let Some(frame) = active() {
            // The native length check before this hook requires three bytes.
            let letters = unsafe { *(ctx.rbx as *const [u8;3]) };
            let m = eu4_harmony_core_native::hooked_memory();
            let Some(flag) = captured_flag(&frame, letters, &m, ctx.r12) else { return Exit::Skip };
            // Both paths construct the local vector before COLORS_FOR_TEXT
            // dispatches to the atlas or the custom design.
            unsafe { (ctx.stack_addr(TAG as isize) as *mut u64).write_unaligned(flag.tag.0) };
            ctx.rsi = flag.tag.0 as usize;
            ctx.r13 = flag.atlas;
            ctx.r14 = usize::from(flag.pattern.is_some());
            #[cfg(feature="dev")]
            {
                let caller = unsafe { *(ctx.frame_addr(0x1b8) as *const usize) };
                if caller == m.at(COMPOSED_RETURN) { note(Use::Composed); }
                else if caller == m.at(DIRECT_RETURN) { note(Use::Direct); }
                if flag.colonial { note(Use::Colonial); }
                if flag.pattern.is_some() { note(Use::Custom); }
            }
            Exit::Captured
        } else {
            ctx.rax = super::native_manager();
            Exit::Native
        }
    }
}

fn fill(ctx: &MidContext, pattern: &Pattern) {
    // Local vector initialization and destruction still run in the game.
    // The values actually read later are these two indices and three RGBA
    // vectors. Each copied float preserves its original bit pattern.
    unsafe {
        (ctx.stack_addr(TEXTURE as isize) as *mut u32).write_unaligned(pattern.texture);
        (ctx.stack_addr(EMBLEM as isize) as *mut u32).write_unaligned(pattern.emblem);
        for (index, color) in pattern.colors.iter().enumerate() {
            (ctx.frame_addr((COLORS + index * 16) as isize) as *mut [u32; 4]).write_unaligned(color.rgba);
        }
    }
}

mid_hook! {
    COLORS_FOR_TEXT(ctx) -> Native = 0x109a576, Atlas = 0x109a6dc, Custom = 0x109a6c3 => {
        if ctx.r14 as u8 == 0 {
            Exit::Atlas
        } else if let Some(frame) = active() {
            if let Some(pattern) = frame.inline(Tag(ctx.rsi as u64)).pattern {
                fill(ctx,pattern);
                Exit::Custom
            } else {
                ctx.r14 = 0;
                Exit::Atlas
            }
        } else {
            Exit::Native
        }
    }
}

mid_hook! {
    SHADER(ctx) -> Native = 0x109a9bb, Captured = 0x109a9c3 => {
        ctx.r10 = unsafe { *((ctx.r12 + GRAPHICS) as *const usize) };
        if let Some(frame) = active() {
            ctx.rax = usize::from(frame.inline(Tag(ctx.rsi as u64)).colonial);
            Exit::Captured
        } else {
            Exit::Native
        }
    }
}

mid_hook! {
    TINT(ctx) -> Native = 0x109aa10, Ordinary = 0x109aa50, Done = 0x109aa75 => {
        if unsafe { *(ctx.stack_addr((TAG+6) as isize) as *const u8) } == 0 {
            Exit::Ordinary
        } else if let Some(frame) = active() {
            if let Some(tint) = frame.inline(Tag(ctx.rsi as u64)).tint {
                unsafe {
                    (ctx.frame_addr(0x90) as *mut [u32;4]).write_unaligned(tint.rgba);
                    (ctx.frame_addr(0xa0) as *mut f32).write_unaligned(0.5);
                }
            }
            Exit::Done
        } else {
            Exit::Native
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn an_active_frame_skips_unknown_tags_before_reading_the_font() {
        use super::super::{activate_for_input, Snapshot};
        assert!(active().is_none());
        {
            let _guard = activate_for_input(&Snapshot::default());
            assert!(captured_flag(&active().unwrap(), *b"XXX", &Memory { base: 0 }, 0).is_none());
        }
        assert!(active().is_none());
    }

    #[test]
    fn the_flag_page_and_selected_coordinates_must_already_exist() {
        let m = Memory { base: 0x140000000 };
        let rows = Object::new(0x30).vector(0, &[0, 0]).vector(0x18, &[0]);
        let wrapper = Object::new(8).u64(0, 1);
        let page = Object::new(0x28)
            .u64(0, wrapper.at() as u64)
            .u64(UV_ROWS, rows.at() as u64)
            .u64(UV_ROWS + 8, (rows.at() + 0x30) as u64)
            .i32(UV_WIDTH, 2)
            .i32(UV_HEIGHT, 2);
        let graphics =
            Object::new(FLAGS_PER_PAGE + 4).vector(FLAG_INDICES, &[258 << 32, 259]).vector(FLAG_PAGES, &[0, page.at() as u64]).i32(FLAGS_PER_PAGE, 256);
        let font = Object::new(INITIALIZED + 1)
            .u64(0, (m.base + BitmapFont::GAME_CLASS) as u64)
            .u64(BitmapFont::CONTEXT, graphics.at() as u64)
            .u64(FLAG_GRAPHICS, graphics.at() as u64);
        assert!(!ready(&m, font.at(), 1).unwrap());
        let font = font.u8(INITIALIZED, 1);
        assert!(ready(&m, font.at(), 1).unwrap());
        font.set(0, &((m.base + BitmapFont::CLASS) as u64).to_le_bytes());
        assert!(!ready(&m, font.at(), 1).unwrap());
        font.set(0, &((m.base + BitmapFont::GAME_CLASS) as u64).to_le_bytes());
        assert!(!ready(&m, font.at(), 0).unwrap());
        assert!(!ready(&m, font.at(), 2).unwrap()); // short final row
        assert!(!ready(&m, font.at(), 4).unwrap()); // missing index
        let frame = super::super::capture::tests::colony(17);
        let resolve = |tag| captured_flag(&frame, tag, &m, font.at());
        assert!(resolve(*b"FRA").unwrap().pattern.is_some());
        assert_eq!(resolve(*b"k_s"), None);
        let indices = m.ptr(graphics.at() + FLAG_INDICES).unwrap();
        m.write(indices, &256i32.to_le_bytes()).unwrap();
        assert_eq!(resolve(*b"k_s").unwrap().atlas, 0);
        assert_eq!(resolve(*b"XXX"), None);
        m.write(indices + 12, &257i32.to_le_bytes()).unwrap();
        assert_eq!(resolve(*b"k_s").unwrap().atlas, 3);
        page.set(UV_WIDTH, &0i32.to_le_bytes());
        assert!(!ready(&m, font.at(), 1).unwrap());
        page.set(UV_WIDTH, &2i32.to_le_bytes());
        page.set(0, &0u64.to_le_bytes());
        assert!(!ready(&m, font.at(), 1).unwrap());
        page.set(0, &wrapper.at().to_le_bytes());
        wrapper.set(0, &0u64.to_le_bytes());
        assert!(!ready(&m, font.at(), 1).unwrap());
        wrapper.set(0, &2u64.to_le_bytes());
        assert!(ready(&m, font.at(), 1).unwrap());
        rows.set(8, &m.ptr(rows.at()).unwrap().to_le_bytes());
        assert!(!ready(&m, font.at(), 1).unwrap());
        page.set(UV_ROWS + 8, &rows.at().to_le_bytes());
        assert!(!ready(&m, font.at(), 1).unwrap());
    }
}
