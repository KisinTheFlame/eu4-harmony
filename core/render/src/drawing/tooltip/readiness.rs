//! Check the exact objects that the tooltip editor and the composed text
//! node will use. Never call a provider or ask a font to load missing data.
use super::{AlertTooltip, TOOLTIPS_WINDOW, WINDOW_GUI};
use crate::drawing::caption_flag_ready;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, game_text,
    memory::Memory,
    objects::{
        gui::{editor, element, functions::EDITOR_FIT_PREFIX},
        BitmapFont, TextTexture,
    },
    points::{GameFunction, Point},
};
use eu4_harmony_core_text::unicode::{caption_font, plain_caption_ready};

const OWNER: usize = 0x1d83788;
const HOLDER: usize = 0x1d99230;
const GRAPHICS: usize = 0xc8;
const FONT_NAME: usize = 0x100;
const WIDTH: usize = 0x140;
const PADDING: usize = 0x144;
const FONT: usize = 0x1e8;
const MEASURE: GameFunction<4> = GameFunction::at(BitmapFont::GET_WIDTH_FN);
const EDITOR_LIMIT: usize = 1_000_000;
// Each hard wrap asks both the game and ICU about a suffix. Bound their
// combined input even for a mod with many overlong lines in one tooltip.
const FIT_BUDGET: usize = 16 * 1024;
const SEPARATOR: &[u8] = b"\n--------------\n";
const ACTIVE: usize = 0x120;
const RECOMPOSE: usize = 0x2d8;
const FONT_COLORS: usize = 0x980;
const GLOBAL_COLORS: usize = 0x2358a60;
// 0x15a0447 triples the byte index, doubles it and then scales by eight.
const COLOR_SIZE: usize = 3 * 2 * 8;
const COLOR: u8 = 0xa7;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x14147a6, "48 8d 05 db ef 96 00 48 89 01", "tooltip owner class").uses(&[OWNER]),
        Point::keep(0x15a0d50, "48 8d 05 d9 84 7f 00 48 89 01 4c 89 91 c8 00 00 00", "tooltip holder class and graphics").uses(&[HOLDER, GRAPHICS]),
        Point::keep(0x15a1166, "48 8d 96 00 01 00 00 48 8b 8e c8 00 00 00 e8 47 a2 f3 ff 48 89 86 e8 01 00 00", "cache the tooltip font by name")
            .uses(&[FONT_NAME, GRAPHICS, FONT]),
        Point::method(HOLDER, 0x88, 0x15a1580, "show a tooltip"),
        Point::method(HOLDER, 0x90, 0x15a15a0, "hide a tooltip"),
        Point::keep(0x1550b43, "c6 83 20 01 00 00 01 80 bb d8 02 00 00 00 0f 84 16 01 00 00 84 c0 0f 85 0e 01 00 00", "recompose a hidden text node on show")
            .uses(&[ACTIVE, RECOMPOSE]),
        Point::method(BitmapFont::GAME_CLASS, BitmapFont::GET_WIDTH, BitmapFont::GET_WIDTH_FN, "measure a tooltip line"),
        Point::keep(MEASURE, "48 8b c4 41 56 48 81 ec f0 00 00 00 0f 29 70 c8", "measure formatted tooltip text"),
        Point::method(BitmapFont::GAME_CLASS, 0xa8, 0x15a0370, "measure the space reserved at the end of a tooltip line"),
        Point::keep(0x15a0370, "48 8b 01 44 0f b6 ca 41 b8 01 00 00 00 48 8d 15 fc 89 7f 00 48 ff 60 60", "reserve the width of one O"),
        Point::keep(0x1d98d80, "4f 00", "character reserved by the editor"),
        Point::keep(0x1dbf598, "0a 09 0d 20", "whitespace trimmed from both tooltip strings"),
        Point::keep(0x1415c8f, "0f 10 05 82 24 91 00 0f 11 00 c6 40 10 00 48 89 44 24 50 41 b8 10 00 00 00", "insert the delayed tooltip separator"),
        Point::keep(0x1d28118, "0a 2d 2d 2d 2d 2d 2d 2d 2d 2d 2d 2d 2d 2d 2d 0a", "delayed tooltip separator"),
        Point::keep(0x1415eb4, "c7 45 70 40 42 0f 00 66 c7 45 74 01 01", "tooltip editor byte limit and formatting").uses(&[EDITOR_LIMIT]),
        Point::keep(
            0x1415ee4,
            "0f b7 91 44 01 00 00 0f b7 c2 66 03 c0 66 03 d0 0f b7 81 40 01 00 00 66 2b c2 66 89 45 f8",
            "tooltip editor width after padding",
        )
        .uses(&[WIDTH, PADDING]),
        Point::keep(0x15374b4, "41 0f b6 95 e4 00 00 00 ff 90 a8 00 00 00 44 8b f0", "reserve the end of every editor line"),
        Point::keep(0x15374ec, "45 33 c0 b2 0a 48 8b cb e8 47 cc 1c 00 83 f8 ff 0f 45 f0", "measure up to the first line feed"),
        Point::keep(0x1537516, "45 0f b6 8d e4 00 00 00 44 8b c6 ff 50 60 41 03 c6 41 0f b7 4d 68 3b c1 0f 8e 98 06 00 00", "accept a fitting line"),
        Point::keep(0x1537534, "45 84 e4 75 39 99 f7 f9", "divide by the editor width on the first overflow"),
        Point::keep(0x1537572, "45 33 c0 b2 20 48 8b cb e8 c1 cb 1c 00 83 f8 ff 0f 84 d8 02 00 00", "hard wrap when there is no space"),
        Point::keep(0x1537592, "4c 8b 52 60", "measure the first word with the same font method"),
        Point::keep(
            0x15375a3,
            "45 0f b6 8d e4 00 00 00 44 8b c0 41 ff d2 42 8d 0c 30 41 0f b7 45 68 3b c8 0f 8f 9e 02 00 00 \
             48 8b d3 49 8b cd e8 43 fc ff ff 44 8b c0 48 8b d3 e8 48 22 00 00 8d 70 01",
            "break at a space when the first word fits",
        ),
        Point::keep(0x153985a, "ba 20 00 00 00 48 8b cf e8 39 c7 4f 00", "find the first space on this line"),
        Point::keep(0x15398f1, "ba 20 00 00 00 e8 a5 c6 4f 00", "find the next space in the fitted prefix"),
        Point::keep(0x1539659, "41 b0 0a 8d 56 01 48 8d 4d 17 e8 b8 6c b5 fe 90 44 8b 43 10 41 8d 48 ff", "replace the trailing space with a line feed"),
        Point::keep(0x1537860, "48 8b d3 49 8b cd e8 a5 f9 ff ff 8b f0", "use the fitted byte count for a long word"),
        Point::keep(0x1537234, "48 8b 89 98 00 00 00 b2 01 48 8b 01 ff 90 a8 00 00 00", "reserve space with the editor font").uses(&[editor::FONT]),
        Point::keep(0x1537260, "44 0f b7 65 68 41 8b c6 99 44 2b e1", "subtract the reserve from the editor width").uses(&[editor::WIDTH]),
        Point::keep(0x1537280, "48 8b 8d 98 00 00 00 44 8b c3 44 0f b6 8d e4 00 00 00 48 8b 11 4c 8b 52 60 49 8b d7 41 ff d2", "fit a formatted prefix")
            .uses(&[editor::FONT, editor::FORMATTING]),
        Point::keep(0x15a041b, "41 80 fa 21 75 22", "reset to the current font color"),
        Point::keep(0x15a0443, "41 0f b6 c2 48 8d 0c 40 48 03 c9 49 8d 14 c9 80 ba 80 09 00 00 a7 74 28", "look up a color in the tooltip font")
            .uses(&[FONT_COLORS]),
        Point::keep(0x15a0483, "48 8d 15 d6 85 db 00 80 3c ca a7 74 22", "look up the global color before reporting a missing color").uses(&[GLOBAL_COLORS]),
        Point::keep(
            0x159b860,
            "3c a7 75 0a ff c7 48 ff c3 e9 2b 01 00 00 3c 40 75 23 49 8b 07 83 c7 03 48 83 c3 03 49 8b cf ff 90 f8 00 00 00",
            "measure color codes and three-byte flags",
        ),
        Point::keep(0x159b895, "3c a3 75 62", "measure a named inline icon"),
        Point::keep(
            0x159b8fb,
            "3c a4 75 09 f3 0f 58 f7 e9 91 00 00 00 3c 7b 75 0e 83 c7 02 f3 41 0f 58 f0 48 83 c3 02 eb 7f",
            "measure currency and key icons",
        ),
    ]
}

pub(super) fn holder(m: &Memory, owner: usize) -> Result<Option<usize>> {
    if owner == 0 || m.ptr(owner)? != m.at(OWNER) {
        return Ok(None);
    }
    let holder = m.ptr(owner + TOOLTIPS_WINDOW)?;
    if holder == 0 || m.ptr(holder)? != m.at(HOLDER) || m.u8(holder + element::DEAD)? != 0 {
        return Ok(None);
    }
    // The owner clears the node's hit target at 0x1414de9. Follow the
    // holder's forward pointer, which both Show and Hide use.
    let node = m.ptr(holder + WINDOW_GUI)?;
    Ok((node != 0 && m.ptr(node)? == m.at(TextTexture::CLASS)).then_some(holder))
}

pub(super) fn ready(m: &Memory, holder: usize, content: &AlertTooltip) -> Result<bool> {
    let node = m.ptr(holder + WINDOW_GUI)?;
    if m.u8(node + TextTexture::FORMATTING)? == 0 {
        return Ok(false);
    }
    // 0x1415bf0 looks up the editor's font by name but sets the color
    // through the cached font. A miss can log and substitute another font.
    let graphics = m.ptr(holder + GRAPHICS)?;
    let font = m.ptr(holder + FONT)?;
    if graphics == 0 || font == 0 || m.ptr(font)? != m.at(BitmapFont::GAME_CLASS) || caption_font(m, graphics, holder + FONT_NAME)? != Some(font) {
        return Ok(false);
    }
    let check = |bytes: &[u8]| supported(m, font, bytes, |tag| caption_flag_ready(m, font, tag));
    if !check(&content.main)? || !check(&content.delayed)? || !wraps_safely(m, holder, font, content)? {
        return Ok(false);
    }
    // Even when 0x1415bf0 skips layout for unchanged text, showing the
    // holder can rebuild its previous texture from the saved node fields.
    if m.u8(node + ACTIVE)? == 0 && m.u8(node + RECOMPOSE)? != 0 {
        return Ok(m.ptr(node + TextTexture::GRAPHICS)? == graphics
            && caption_font(m, graphics, node + TextTexture::FONT_NAME)? == Some(font)
            && check(&game_string::read(m, node + TextTexture::LABEL)?)?);
    }
    Ok(true)
}

/// The editor (0x1537480) accepts the line up to LF if it fits. Otherwise,
/// if the first word fits, 0x1539820 picks a space to replace with LF.
/// Thus every possible next line starts with another complete word. Only
/// the long-word path uses 0x1537210's count directly: a character boundary
/// can still split @ENG or make a color marker consume the inserted LF.
fn wraps_safely(m: &Memory, holder: usize, font: usize, content: &AlertTooltip) -> Result<bool> {
    let separator = if content.delayed.is_empty() { &[][..] } else { SEPARATOR };
    // supported() has already excluded other ASCII whitespace and NUL.
    let parts = [content.main.trim_ascii(), separator, content.delayed.trim_ascii()];
    let length = parts.iter().map(|s| s.len()).sum::<usize>();
    if length > EDITOR_LIMIT {
        return Ok(false);
    }
    // Even on a plain line, 0x153753a divides by the editor width and
    // 0x1537210 needs a positive width after reserving the O.
    let width = i32::from(m.u16(holder + WIDTH)?) - 3 * i32::from(m.u16(holder + PADDING)?);
    let reserve = MEASURE.call(m, [font, c"O".as_ptr() as usize, 1, 1])? as i32;
    if reserve < 0 || width <= reserve {
        return Ok(false);
    }
    if !parts.iter().any(|s| s.contains(&b'@') || (s.contains(&COLOR) && game_text::chars(s).any(|(c, _)| c == '§'))) {
        return Ok(true);
    }
    // Only validated text reaches the width loop. It skips colors, reads
    // resident glyphs and kerning, and adds the fixed flag advance without
    // looking up a country. The Unicode glyph hook needs a trailing NUL.
    let mut buffer = Vec::with_capacity(length + 1);
    buffer.extend_from_slice(parts[0]);
    buffer.extend_from_slice(separator);
    buffer.extend_from_slice(parts[2]);
    buffer.push(0);
    let measure = |bytes: &[u8]| MEASURE.call(m, [font, bytes.as_ptr() as usize, bytes.len(), 1]).map(|w| w as i32);
    let mut budget = FIT_BUDGET;
    for word in buffer[..length].split(|b| matches!(b, b' ' | b'\n')) {
        if word.is_empty() {
            continue;
        }
        let measured = measure(word)?;
        if measured < 0 {
            return Ok(false);
        }
        if measured <= width - reserve {
            continue;
        }
        // Keep flags and short words on the full pass. For a long run
        // (e.g. Chinese with colored numbers), accept one native hard
        // wrap between complete tokens when the rest of the word fits.
        if word.len() <= game_string::INLINE || word.contains(&b'@') {
            return Ok(false);
        }
        let start = word.as_ptr() as usize - buffer.as_ptr() as usize;
        let mut safe_cut = |rest: &[u8]| -> Result<bool> {
            if rest.len() > budget {
                return Ok(false);
            }
            budget -= rest.len();
            let cut = fitted(m, font, width as u16, rest)?;
            Ok(cut > 0
                && cut < word.len()
                && game_text::floor_boundary(word, cut) == cut
                && !matches!(game_text::char_before(word, cut), Some(('§', _)))
                && (0..=width - reserve).contains(&measure(&word[cut..])?))
        };
        if !safe_cut(&buffer[start..])? {
            return Ok(false);
        }
        // 0x1415bf0 may also pass just the main text to the editor. Its
        // shorter suffix changes the fit search and ICU's input.
        if start < parts[0].len() && !separator.is_empty() {
            let mut main = parts[0][start..].to_vec();
            main.push(0);
            if !safe_cut(&main)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// The hooked 0x1537210 only reads these three editor fields and the
/// string. It probes byte counts against the complete remaining text,
/// then the Unicode module backs up to an allowed break. Keep the NUL
/// after that text even when the width loop stops inside a character.
fn fitted(m: &Memory, font: usize, width: u16, rest: &[u8]) -> Result<usize> {
    let len = rest.len() - 1;
    debug_assert!(len > game_string::INLINE && rest[len] == 0);
    #[repr(align(8))]
    struct Editor([u8; editor::FORMATTING + 1]);
    let mut editor = Editor([0; editor::FORMATTING + 1]);
    let bytes = &mut editor.0;
    bytes[editor::FONT..editor::FONT + 8].copy_from_slice(&font.to_le_bytes());
    bytes[editor::WIDTH..editor::WIDTH + 2].copy_from_slice(&width.to_le_bytes());
    bytes[editor::FORMATTING] = 1;
    let string = [rest.as_ptr() as usize, 0, len, len];
    EDITOR_FIT_PREFIX.call(m, [editor.0.as_ptr() as usize, string.as_ptr() as usize])
}

/// 0x15a0410 reports a missing color to the log on its first use. Both
/// tables use the color marker itself as the missing-entry sentinel.
fn color_ready(m: &Memory, font: usize, code: u8, silent: impl FnOnce(u8) -> bool) -> Result<bool> {
    let offset = usize::from(code) * COLOR_SIZE;
    Ok(code == b'!'
        || (code.is_ascii_alphanumeric() && (m.u8(font + FONT_COLORS + offset)? != COLOR || m.u8(m.at(GLOBAL_COLORS) + offset)? != COLOR || silent(code))))
}

/// The editor and the font see game text. Step over whole characters so
/// continuation bytes cannot turn into color or icon markers. Icon width
/// alone can load a sprite (0x109ad40), before the first pixel is drawn.
fn supported(m: &Memory, font: usize, mut bytes: &[u8], mut flag: impl FnMut([u8; 3]) -> Result<bool>) -> Result<bool> {
    while let Some((&first, rest)) = bytes.split_first() {
        bytes = match first {
            COLOR => match rest.split_first() {
                Some((&code, tail)) if color_ready(m, font, code, |c| crate::drawing::HOOKS.get().is_some_and(|h| (h.missing_color_is_silent)(c)))? => tail,
                _ => return Ok(false),
            },
            b'@' => {
                let Some((tag, tail)) = rest.split_first_chunk::<3>() else { return Ok(false) };
                if !tag.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') || !flag(*tag)? {
                    return Ok(false);
                }
                tail
            }
            0xa3 | 0xa4 | b'{' | b'}' | b'$' => return Ok(false),
            b'\n' | b'\r' | b' ' => rest,
            byte if byte.is_ascii_graphic() => rest,
            _ => {
                let (character, tail) = bytes.split_at(game_text::len_at(bytes, 0));
                if !plain_caption_ready(font, character) {
                    return Ok(false);
                }
                tail
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::GuiPos;
    use eu4_harmony_core_native::{
        objects::{GraphicsContext, TextureEntry, TextureManager},
        test_image::{Image, Object},
    };

    fn test_image() -> Image {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(MEASURE.rva(), width as *const ());
        image.function(EDITOR_FIT_PREFIX.rva(), fit as *const ());
        image
    }

    // Simulate a font with two-unit glyphs, including multibyte characters.
    unsafe extern "C" fn width(_: usize, text: *const u8, len: usize, formatting: usize) -> i32 {
        let mut bytes = unsafe { std::slice::from_raw_parts(text, len + 1) };
        if formatting != 1 || !matches!(bytes[len], 0 | b' ' | b'\n') {
            return -1;
        }
        bytes = &bytes[..len];
        let mut total = 0;
        while !bytes.is_empty() {
            let (advance, size) = match bytes[0] {
                b'@' => (18, 4),
                COLOR => (0, 2),
                _ => (2, game_text::len_at(bytes, 0)),
            };
            let Some(rest) = bytes.get(size..) else { return -1 };
            bytes = rest;
            total += advance;
        }
        total
    }

    unsafe extern "C" fn fit(editor: usize, string: *const u8) -> usize {
        let bytes = unsafe { game_string::text(string) };
        let font = unsafe { *((editor + editor::FONT) as *const usize) };
        let width = unsafe { *((editor + editor::WIDTH) as *const u16) };
        let formatting = unsafe { *((editor + editor::FORMATTING) as *const u8) };
        if font != 1 || formatting != 1 {
            return 0;
        }
        if width == 32 && bytes.starts_with(b"123456789012345\xa7Yx") {
            return if bytes.len() == 18 { 16 } else { 15 };
        }
        if width != 50 || !bytes.ends_with(&game_text::from_str("\n\n§G右键点击以忽略§!")) {
            return 0;
        }
        // The game's observed hard breaks for these two alert strings.
        for prefix in ["你需要至少3个宿敌，以消除对力量投射和得分的惩", "您的国家需要至少§Y8§!个议会席位，而现在仅有§R5§!个。如"]
        {
            let prefix = game_text::from_str(prefix);
            if bytes.starts_with(&prefix) {
                return prefix.len();
            }
        }
        0
    }

    #[test]
    fn formatted_alerts_can_wrap_within_a_plain_run() {
        let image = test_image();
        let m = image.memory();
        let holder = Object::new(PADDING + 4).i32(WIDTH, 50);
        let check = |main: &str, delayed: &str| {
            let text = AlertTooltip { main: game_text::from_str(main), delayed: game_text::from_str(delayed), flags: [1; 4], position: GuiPos::new(0, 0) };
            wraps_safely(m, holder.at(), 1, &text).unwrap()
        };
        assert!(check("§Y宿敌太少§!", "你需要至少3个宿敌，以消除对力量投射和得分的惩罚。\n\n§G右键点击以忽略§!"));
        assert!(check(
            "§Y议会中席位太少。§!",
            "您的国家需要至少§Y8§!个议会席位，而现在仅有§R5§!个。如果你不增加席位数量，剩余席位将自动分配。\n\n§G右键点击以忽略§!",
        ));
    }

    #[test]
    fn wrapping_must_preserve_codes_in_both_strings() {
        let image = test_image();
        let m = image.memory();
        // Each word may use 30 units after padding and the reserved O.
        let holder = Object::new(PADDING + 4).i32(WIDTH, 38).i32(PADDING, 2);
        let check = |main: &str, delayed: &str| {
            let text = AlertTooltip { main: game_text::from_str(main), delayed: game_text::from_str(delayed), flags: [1; 4], position: GuiPos::new(0, 0) };
            wraps_safely(m, holder.at(), 1, &text).unwrap()
        };
        assert!(check("  §Y123456@ENG§! @ENG  @FRA\n@ENG\r ", "大国正大国正@ENG"));
        assert!(!check("1234567@ENG", ""));
        assert!(!check("@ENG@FRA", ""));
        assert!(!check("@ENG\n1234567@FRA", ""));
        assert!(!check("first word", "1234567@FRA"));
        assert!(!check("123456\r@ENG", "")); // A CR is not a line break.
        assert!(!check("123456789012345§Yx", ""));
        // The combined text breaks before §Y. The shorter main-only text
        // would insert a line feed between the marker and its color.
        assert!(!check("123456789012345§Yx", "later"));
        assert!(check("ok", "123456789012345§Yx\nmore"));
        holder.set(WIDTH, &26u16.to_le_bytes());
        assert!(check("@ENG", ""));
        assert!(!check("@ENG", "x")); // The separator is too wide.
        holder.set(WIDTH, &11u16.to_le_bytes());
        assert!(!check("@ENG", ""));
        assert!(check("大国", "")); // The A7 here is a continuation byte.
        for width in [5u16, 6, 7, 8] {
            holder.set(WIDTH, &width.to_le_bytes());
            assert!(!check("plain", ""));
        }
    }

    #[test]
    fn the_byte_limit_counts_the_separator_even_when_the_delayed_string_is_trimmed() {
        let image = test_image();
        let m = image.memory();
        let holder = Object::new(PADDING + 4).i32(WIDTH, 360);
        let mut text = AlertTooltip { main: vec![b'a'; EDITOR_LIMIT - SEPARATOR.len()], delayed: vec![b' '], flags: [1; 4], position: GuiPos::new(0, 0) };
        assert!(wraps_safely(m, holder.at(), 1, &text).unwrap());
        text.delayed.push(b'x');
        assert!(!wraps_safely(m, holder.at(), 1, &text).unwrap());
    }

    #[test]
    fn only_whole_game_codes_and_available_flags_reach_layout() {
        let m = Memory { base: 0 };
        let font = Object::new(FONT_COLORS + 256 * COLOR_SIZE);
        let check = |label: &str| supported(&m, font.at(), &game_text::from_str(label), |tag| Ok(matches!(&tag, b"ENG" | b"C00"))).unwrap();
        for text in ["", "§YYou have a free Advisor Slot§!", "§R-1.5%§!\n§G+2§!", "§W@ENG@C00§!"] {
            assert!(check(text), "{text:?}");
        }
        for text in ["§", "§@ENG", "A\0@ENG", "@", "@EN", "@E\nG", "@ENG@FRA", "£gold£", "¤", "{1}", "$KEY$", "大"] {
            assert!(!check(text), "{text:?}");
        }
    }

    #[test]
    fn a_tooltip_needs_its_named_font_page_and_all_text_it_may_show() {
        let image = test_image();
        let m = image.memory();
        image.u64(BitmapFont::GAME_CLASS + 0x40, (m.base + 0x1596660) as u64).u64(BitmapFont::GAME_CLASS + 0x70, (m.base + 0x159ec30) as u64);
        let page = Object::new(8).u64(0, 1);
        let mut entry = [0; TextureEntry::SIZE / 8];
        entry[0] = page.at() as u64;
        let manager = Object::new(24).vector(TextureManager::ENTRIES, &entry);
        let font = Object::new(FONT_COLORS + 256 * COLOR_SIZE).u64(0, m.at(BitmapFont::GAME_CLASS) as u64).string(BitmapFont::NAME, "vic_18");
        let graphics = Object::new(GraphicsContext::TEXTURE_MANAGER + 8)
            .points_to(GraphicsContext::TEXTURE_MANAGER, manager)
            .i32(0xdc, 1)
            .points_to(0xe0, Object::new(8).points_to(0, Object::new(16).u64(0, font.at() as u64)));
        font.set(BitmapFont::CONTEXT, &graphics.at().to_le_bytes());
        let holder =
            Object::new(FONT + 8).u64(0, m.at(HOLDER) as u64).u64(GRAPHICS, graphics.at() as u64).u64(FONT, font.at() as u64).string(FONT_NAME, "vic_18");
        holder.set(WIDTH, &360u16.to_le_bytes());
        let node = Object::new(TextTexture::FORMATTING + 1)
            .u64(0, m.at(TextTexture::CLASS) as u64)
            .u8(TextTexture::FORMATTING, 1)
            .u64(TextTexture::GRAPHICS, graphics.at() as u64)
            .string(TextTexture::FONT_NAME, "vic_18")
            .string(TextTexture::LABEL, "@ENG");
        holder.set(WINDOW_GUI, &node.at().to_le_bytes());
        let owner = Object::new(16).u64(0, m.at(OWNER) as u64).u64(TOOLTIPS_WINDOW, holder.at() as u64);
        let mut text = AlertTooltip { main: b"England".to_vec(), delayed: vec![], flags: [1, 0, 0, 1], position: GuiPos::new(0, 0) };
        let can_show = |text: &AlertTooltip| super::holder(m, owner.at()).unwrap().is_some_and(|holder| ready(m, holder, text).unwrap());
        assert!(can_show(&text));
        let yellow = usize::from(b'Y') * COLOR_SIZE;
        text.main = game_text::from_str("§YEngland§!");
        font.set(FONT_COLORS + yellow, &[COLOR]);
        image.i32(GLOBAL_COLORS + yellow, i32::from(COLOR));
        assert!(!can_show(&text));
        image.i32(GLOBAL_COLORS + yellow, 0);
        assert!(can_show(&text));
        let missing = usize::from(b'D') * COLOR_SIZE;
        font.set(FONT_COLORS + missing, &[COLOR]);
        image.i32(GLOBAL_COLORS + missing, i32::from(COLOR));
        assert!(!color_ready(m, font.at(), b'D', |_| false).unwrap());
        assert!(color_ready(m, font.at(), b'D', |code| code == b'D').unwrap());
        assert!(!color_ready(m, font.at(), b'@', |_| true).unwrap());
        text.delayed = b"@ENG".to_vec();
        assert!(!can_show(&text));
        text.delayed.clear();
        node.set(RECOMPOSE, &[1]);
        assert!(!can_show(&text));
        node.set(ACTIVE, &[1]);
        assert!(can_show(&text));
        page.set(0, &0usize.to_le_bytes());
        assert!(!can_show(&text));
        page.set(0, &1usize.to_le_bytes());
        holder.set(FONT_NAME, b"vic_19");
        assert!(!can_show(&text));
        holder.set(FONT_NAME, b"vic_18");
        holder.set(element::DEAD, &[1]);
        assert_eq!(super::holder(m, owner.at()).unwrap(), None);
    }
}
