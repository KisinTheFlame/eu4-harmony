//! Check the exact objects that the tooltip editor and the composed text
//! node will use. Never call a provider or ask a font to load missing data,
//! and never release unvalidated `@TAG` flags, lazy icons (0xa3/0xa4), or unsafe
//! line-wraps to native composition during lock-free L1 turns.
use super::{TOOLTIPS_WINDOW, WINDOW_GUI};
use crate::drawing::resources::{self, Readiness};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, game_text,
    memory::Memory,
    objects::{gui::functions::EDITOR_FIT_PREFIX, BitmapFont, GuiEditor, GuiElement, TextTexture},
    points::{GameFunction, Point},
};

use eu4_harmony_core_text::unicode::{caption_font, caption_glyphs, prepare_glyph, CaptionGlyph, GlyphRequest};

pub(super) const OWNER: usize = 0x1d83788;
pub(super) const CACHED_TEXT: usize = 0x30;
pub(super) const HOLDER: usize = 0x1d99230;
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
const SAVED_WIDTH: usize = 0x218;
const SAVED_PADDING: usize = 0x21c;
const COLOR: u8 = 0xa7;

pub(super) fn points() -> Vec<Point> {
    vec![
        // In the full build Unicode text handling owns this entry. Standalone
        // render tests install only the drawing and native dependency points.
        #[cfg(test)]
        Point::keep(EDITOR_FIT_PREFIX, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48", "editor line fit"),
        Point::keep(0x14147a6, "48 8d 05 db ef 96 00 48 89 01", "tooltip owner class").uses(&[OWNER]),
        Point::keep(0x15a0d50, "48 8d 05 d9 84 7f 00 48 89 01 4c 89 91 c8 00 00 00", "tooltip holder class and graphics").uses(&[HOLDER, GRAPHICS]),
        Point::keep(0x15a1166, "48 8d 96 00 01 00 00 48 8b 8e c8 00 00 00 e8 47 a2 f3 ff 48 89 86 e8 01 00 00", "cache the tooltip font by name")
            .uses(&[FONT_NAME, GRAPHICS, FONT]),
        Point::method(HOLDER, 0x88, 0x15a1580, "show a tooltip"),
        Point::method(HOLDER, 0x90, 0x15a15a0, "hide a tooltip"),
        Point::keep(0x15a1580, "c6 81 c5 00 00 00 01 48 8b 89 d0 00 00 00 48 8b 01 48 ff 60 60", "show and activate the tooltip node")
            .uses(&[GuiElement::VISIBLE, WINDOW_GUI]),
        Point::keep(TextTexture::ACTIVATE, "48 89 5c 24 08 57 48 83 ec 70 48 8b d9 48 8b 01 ff 50 70", "check the previous active state before showing text"),
        Point::keep(0x1148230, "0f b6 81 20 01 00 00 c3", "return the node's active byte").uses(&[TextTexture::ACTIVE]),
        Point::keep(0x14160ae, "49 8b 84 24 44 01 00 00 48 89 44 24 38 66 44 89 7c 24 30 41 0f b7 84 24 40 01 00 00 66 89 44 24 28",
            "pass the tooltip padding and width to composition").uses(&[PADDING, WIDTH]),
        Point::keep(0x1551316, "44 0f b7 75 78 66 44 89 75 68 66 45 89 b4 24 18 02 00 00 44 0f b7 ad 80 00 00 00 66 45 89 ac 24 1a 02 00 00 48 8b 85 88 00 00 00 49 89 84 24 1c 02 00 00",
            "save the width and padding of active composed text").uses(&[SAVED_WIDTH, SAVED_PADDING]),
        Point::keep(0x1550b43, "c6 83 20 01 00 00 01 80 bb d8 02 00 00 00 0f 84 16 01 00 00 84 c0 0f 85 0e 01 00 00", "recompose a hidden text node on show")
            .uses(&[TextTexture::ACTIVE, TextTexture::RECOMPOSE]),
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
        Point::keep(0x1537234, "48 8b 89 98 00 00 00 b2 01 48 8b 01 ff 90 a8 00 00 00", "reserve space with the editor font").uses(&[GuiEditor::FONT]),
        Point::keep(0x1537260, "44 0f b7 65 68 41 8b c6 99 44 2b e1", "subtract the reserve from the editor width").uses(&[GuiEditor::WIDTH]),
        Point::keep(0x1537280, "48 8b 8d 98 00 00 00 44 8b c3 44 0f b6 8d e4 00 00 00 48 8b 11 4c 8b 52 60 49 8b d7 41 ff d2", "fit a formatted prefix")
            .uses(&[GuiEditor::FONT, GuiEditor::FORMATTING]),
    ]
}

pub(super) fn holder(m: &Memory, owner: usize) -> Result<Option<usize>> {
    if owner == 0 || m.ptr(owner)? != m.at(OWNER) {
        return Ok(None);
    }
    let holder = m.ptr(owner + TOOLTIPS_WINDOW)?;
    if holder == 0 || m.ptr(holder)? != m.at(HOLDER) || m.u8(holder + GuiElement::DEAD)? != 0 {
        return Ok(None);
    }
    let node = m.ptr(holder + WINDOW_GUI)?;
    Ok((node != 0 && m.ptr(node)? == m.at(TextTexture::CLASS)).then_some(holder))
}

pub(super) fn font(m: &Memory, holder: usize) -> Result<Option<usize>> {
    let graphics = m.ptr(holder + GRAPHICS)?;
    let font = m.ptr(holder + FONT)?;
    if graphics == 0 || font == 0 || m.ptr(font)? != m.at(BitmapFont::GAME_CLASS) || caption_font(m, graphics, holder + FONT_NAME)? != Some(font) {
        return Ok(None);
    }
    Ok(Some(font))
}

/// The exact text the editor is about to receive, after the game's clock
/// selected either the main text alone or the expanded tooltip.
pub(super) fn check(m: &Memory, holder: usize, text: &[u8], cached_owner: Option<usize>) -> Result<Readiness> {
    let node = m.ptr(holder + WINDOW_GUI)?;
    if text.len() > EDITOR_LIMIT || m.u8(node + TextTexture::FORMATTING)? == 0 {
        return Ok(Readiness::Native);
    }
    let Some(font) = font(m, holder)? else { return Ok(Readiness::Native) };
    let active = m.u8(node + TextTexture::ACTIVE)? != 0;
    let saved_font = || -> Result<bool> {
        let graphics = m.ptr(holder + GRAPHICS)?;
        Ok(m.ptr(node + TextTexture::GRAPHICS)? == graphics && caption_font(m, graphics, node + TextTexture::FONT_NAME)? == Some(font))
    };
    if let Some(owner) = cached_owner {
        if active
            && !text.is_empty()
            && !text.contains(&0)
            && m.u8(holder + GuiElement::VISIBLE)? != 0
            && m.u16(holder + WIDTH)? == m.u16(node + SAVED_WIDTH)?
            && m.u64(holder + PADDING)? == m.u64(node + SAVED_PADDING)?
            && m.i32(node + TextTexture::SIZE)? > 0
            && m.i32(node + TextTexture::SIZE + 4)? > 0
            && resources::texture_ready(m, node + TextTexture::TEXTURE)?
            && saved_font()?
            && game_string::read(m, owner + CACHED_TEXT)? == text
        {
            return Ok(Readiness::Ready);
        }
    }
    let hidden = if !active && m.u8(node + TextTexture::RECOMPOSE)? != 0 {
        if !saved_font()? {
            return Ok(Readiness::Native);
        }
        Some(game_string::read(m, node + TextTexture::LABEL)?)
    } else {
        None
    };
    let resources = resources::tooltip(m, font, text, hidden.as_deref())?;
    if resources.ready() && !wraps_safely(m, holder, font, text)? {
        return Ok(Readiness::Native);
    }
    Ok(resources)
}

/// Three-byte inline country flag tag (`@TAG`) scanned from formatted tooltip
/// bytes during GUI-local layout preparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InlineFlagTag([u8; 3]);

impl InlineFlagTag {
    pub const fn new(bytes: [u8; 3]) -> Self {
        Self(bytes)
    }

    pub const fn as_bytes(&self) -> &[u8; 3] {
        &self.0
    }
}

/// Inline flag tags, explicit line count, and distinct multibyte Unicode
/// scalar count extracted from selected tooltip bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TooltipLayoutTokens {
    pub flag_tags: Vec<InlineFlagTag>,
    pub line_count: usize,
    pub unicode_scalars: usize,
}

/// Summary of GUI-local glyph, flag, and line-layout preparation performed
/// directly from a single published hover evaluation when [`check`] returned
/// [`Readiness::Native`] or [`Readiness::Pending`], without re-invoking any
/// native world provider.
///
/// `ready_to_compose` becomes `true` *only* when every glyph reached
/// [`CaptionGlyph::Ready`] *and* a post-preparation [`check`] confirms that
/// formatting, hidden `RECOMPOSE`, inline `@TAG` flag atlas readiness
/// (`flags::caption_flag_ready`), absence of lazy-loaded sprite icons (0xa3/0xa4),
/// and [`wraps_safely`] line-wrapping all pass. Otherwise the GUI retains its
/// previous pixels and retries local preparation from the *same* stored
/// published strings on a subsequent frame without ever letting lock-free L1
/// composition reach `CountryManager` / `CWorld` or bake missing glyphs into
/// `CACHED_TEXT`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalTooltipPreparation {
    pub unicode_scalars: usize,
    pub missing_glyphs: usize,
    pub ready_glyphs: usize,
    pub flag_tags: Vec<InlineFlagTag>,
    pub line_count: usize,
    pub ready_to_compose: bool,
}

/// Extracts inline `@TAG` three-byte flag references, explicit line breaks, and
/// distinct multibyte Unicode scalar count from `text` so local layout
/// preparation inspects the exact selected bytes (including simultaneously due
/// main and delayed strings on first show).
pub fn scan_local_layout_tokens(text: &[u8]) -> TooltipLayoutTokens {
    let mut flags = Vec::new();
    let mut lines = 1usize;
    let mut rest = text;
    while let Some((&first, tail)) = rest.split_first() {
        if first == b'\n' {
            lines += 1;
            rest = tail;
        } else if first == COLOR {
            rest = tail.get(1..).unwrap_or(&[]);
        } else if first == b'@' {
            if let Some((tag, after_tag)) = tail.split_first_chunk::<3>() {
                if tag.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') {
                    let wrapped = InlineFlagTag::new(*tag);
                    if !flags.contains(&wrapped) {
                        flags.push(wrapped);
                    }
                    rest = after_tag;
                    continue;
                }
            }
            rest = tail;
        } else {
            let step = game_text::len_at(rest, 0).max(1);
            rest = rest.get(step..).unwrap_or(&[]);
        }
    }
    let mut distinct_scalars: Vec<char> = Vec::new();
    for (c, span) in game_text::chars(text) {
        if span.len() > 1 && !distinct_scalars.contains(&c) {
            distinct_scalars.push(c);
        }
    }
    TooltipLayoutTokens { flag_tags: flags, line_count: lines, unicode_scalars: distinct_scalars.len() }
}

/// Advances missing Unicode glyph preparation on the GUI from the *same*
/// published hover result and re-verifies full L1 composition safety via
/// [`check`] (`FORMATTING`, `RECOMPOSE`, `flags::caption_flag_ready` for every
/// `@TAG`, no lazy 0xa3/0xa4 sprite loads, and [`wraps_safely`]).
pub(super) fn prepare_local_from_result(m: &Memory, holder: usize, text: &[u8]) -> Result<Option<LocalTooltipPreparation>> {
    if text.len() > EDITOR_LIMIT {
        return Ok(None);
    }
    let node = m.ptr(holder + WINDOW_GUI)?;
    if node == 0 || m.u8(node + TextTexture::FORMATTING)? == 0 {
        return Ok(None);
    }
    let Some(font_addr) = font(m, holder)? else { return Ok(None) };
    let editor_width = i32::from(m.u16(holder + WIDTH)?) - 3 * i32::from(m.u16(holder + PADDING)?);
    if editor_width <= 0 {
        return Ok(None);
    }

    let tokens = scan_local_layout_tokens(text);
    let mut missing: Vec<GlyphRequest> = Vec::new();
    let scalars = game_text::chars(text).filter_map(|(c, span)| (span.len() > 1).then_some(c));
    let _ = caption_glyphs(font_addr, scalars, |req| {
        if !missing.contains(&req) {
            missing.push(req);
        }
    });

    let mut ready_glyphs = 0usize;
    if !crate::d3d9::stream::full() {
        for &req in &missing {
            if crate::d3d9::stream::full() {
                break;
            }
            match prepare_glyph(req, crate::d3d9::stream::full) {
                CaptionGlyph::Ready => {
                    ready_glyphs += 1;
                }
                CaptionGlyph::Busy => break,
                CaptionGlyph::Missing | CaptionGlyph::Unsupported | CaptionGlyph::InvalidFont => {}
            }
        }
    }

    // Re-run the complete `check` gate (`resources::tooltip` + `wraps_safely`)
    // before certifying `ready_to_compose`: only if all glyphs are resident,
    // all `@TAG` atlas pages pass `flags::caption_flag_ready`, no lazy 0xa3/0xa4
    // sprite icon or unresolved color can run, and `wraps_safely` succeeds may
    // lock-free composition proceed!
    let all_glyphs_ready = ready_glyphs == missing.len();
    let ready_to_compose = all_glyphs_ready && check(m, holder, text, None)?.ready();

    Ok(Some(LocalTooltipPreparation {
        unicode_scalars: tokens.unicode_scalars,
        missing_glyphs: missing.len(),
        ready_glyphs,
        flag_tags: tokens.flag_tags,
        line_count: tokens.line_count,
        ready_to_compose,
    }))
}

fn wraps_safely(m: &Memory, holder: usize, font: usize, text: &[u8]) -> Result<bool> {
    let length = text.len();
    if length > EDITOR_LIMIT {
        return Ok(false);
    }
    let width = i32::from(m.u16(holder + WIDTH)?) - 3 * i32::from(m.u16(holder + PADDING)?);
    let reserve = MEASURE.call(m, [font, c"O".as_ptr() as usize, 1, 1])? as i32;
    if reserve < 0 || width <= reserve {
        return Ok(false);
    }
    if !text.contains(&b'@') && !(text.contains(&COLOR) && game_text::chars(text).any(|(c, _)| c == '§')) {
        return Ok(true);
    }
    let mut buffer = Vec::with_capacity(length + 1);
    buffer.extend_from_slice(text);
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
        if word.len() <= game_string::INLINE || word.contains(&b'@') {
            return Ok(false);
        }
        let start = word.as_ptr() as usize - buffer.as_ptr() as usize;
        let rest = &buffer[start..];
        if rest.len() > budget {
            return Ok(false);
        }
        budget -= rest.len();
        let cut = fitted(m, font, width as u16, rest)?;
        if cut == 0
            || cut >= word.len()
            || game_text::floor_boundary(word, cut) != cut
            || matches!(game_text::char_before(word, cut), Some(('§', _)))
            || !(0..=width - reserve).contains(&measure(&word[cut..])?)
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn fitted(m: &Memory, font: usize, width: u16, rest: &[u8]) -> Result<usize> {
    let len = rest.len() - 1;
    debug_assert!(len > game_string::INLINE && rest[len] == 0);
    #[repr(align(8))]
    struct Editor([u8; GuiEditor::FORMATTING + 1]);
    let mut editor = Editor([0; GuiEditor::FORMATTING + 1]);
    let bytes = &mut editor.0;
    bytes[GuiEditor::FONT..GuiEditor::FONT + 8].copy_from_slice(&font.to_le_bytes());
    bytes[GuiEditor::WIDTH..GuiEditor::WIDTH + 2].copy_from_slice(&width.to_le_bytes());
    bytes[GuiEditor::FORMATTING] = 1;
    let string = [rest.as_ptr() as usize, 0, len, len];
    EDITOR_FIT_PREFIX.call(m, [editor.0.as_ptr() as usize, string.as_ptr() as usize])
}

#[cfg(test)]
pub(super) use tests::with_active_tooltip;

#[cfg(test)]
mod tests {
    use super::*;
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
        let font = unsafe { *((editor + GuiEditor::FONT) as *const usize) };
        let width = unsafe { *((editor + GuiEditor::WIDTH) as *const u16) };
        let formatting = unsafe { *((editor + GuiEditor::FORMATTING) as *const u8) };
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
        let check = |text: &str| wraps_safely(m, holder.at(), 1, &game_text::from_str(text)).unwrap();
        assert!(check("§Y宿敌太少§!\n--------------\n你需要至少3个宿敌，以消除对力量投射和得分的惩罚。\n\n§G右键点击以忽略§!"));
        assert!(check(
            "§Y议会中席位太少。§!\n--------------\n您的国家需要至少§Y8§!个议会席位，而现在仅有§R5§!个。如果你不增加席位数量，剩余席位将自动分配。\n\n§G右键点击以忽略§!",
        ));
    }

    #[test]
    fn wrapping_must_preserve_codes_in_the_selected_text() {
        let image = test_image();
        let m = image.memory();
        // Each word may use 30 units after padding and the reserved O.
        let holder = Object::new(PADDING + 4).i32(WIDTH, 38).i32(PADDING, 2);
        let check = |text: &str| wraps_safely(m, holder.at(), 1, &game_text::from_str(text)).unwrap();
        assert!(check("§Y123456@ENG§! @ENG  @FRA\n@ENG\n--------------\n大国正大国正@ENG"));
        assert!(!check("1234567@ENG"));
        assert!(!check("@ENG@FRA"));
        assert!(!check("@ENG\n1234567@FRA"));
        assert!(!check("first word\n--------------\n1234567@FRA"));
        assert!(!check("123456\r@ENG")); // A CR is not a line break.
        assert!(!check("123456789012345§Yx"));
        // The combined text breaks before §Y. The shorter main-only text
        // would insert a line feed between the marker and its color.
        assert!(check("123456789012345§Yx\n--------------\nlater"));
        assert!(check("ok\n--------------\n123456789012345§Yx\nmore"));
        holder.set(WIDTH, &26u16.to_le_bytes());
        assert!(check("@ENG"));
        assert!(!check("@ENG\n--------------\nx")); // The separator is too wide.
        holder.set(WIDTH, &11u16.to_le_bytes());
        assert!(!check("@ENG"));
        assert!(check("大国")); // The A7 here is a continuation byte.
        for width in [5u16, 6, 7, 8] {
            holder.set(WIDTH, &width.to_le_bytes());
            assert!(!check("plain"));
        }
    }

    #[test]
    fn the_byte_limit_counts_the_separator_even_when_the_delayed_string_is_trimmed() {
        let image = test_image();
        let m = image.memory();
        let holder = Object::new(PADDING + 4).i32(WIDTH, 360);
        let separator = b"\n--------------\n";
        let mut text = vec![b'a'; EDITOR_LIMIT - separator.len()];
        text.extend_from_slice(separator);
        assert!(wraps_safely(m, holder.at(), 1, &text).unwrap());
        text.push(b'x');
        assert!(!wraps_safely(m, holder.at(), 1, &text).unwrap());
    }

    fn with_tooltip(run: impl FnOnce(&Memory, Object, Object, Object, Object)) {
        let image = test_image();
        let m = image.memory();
        image.u64(BitmapFont::GAME_CLASS + 0x40, (m.base + 0x1596660) as u64).u64(BitmapFont::GAME_CLASS + 0x70, (m.base + 0x159ec30) as u64);
        let page = Object::new(8).u64(0, 1);
        let mut entry = [0; TextureEntry::SIZE / 8];
        entry[0] = page.at() as u64;
        let manager = Object::new(24).vector(TextureManager::ENTRIES, &entry);
        let font = Object::new(BitmapFont::PAGE_INDEX + 4 + 0x3000).u64(0, m.at(BitmapFont::GAME_CLASS) as u64).string(BitmapFont::NAME, "vic_18");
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
        let owner = Object::new(super::super::published::TARGET + 8).u64(0, m.at(OWNER) as u64).u64(TOOLTIPS_WINDOW, holder.at() as u64);
        run(m, owner, holder, node, page);
    }

    pub(in crate::drawing::tooltip) fn with_active_tooltip(run: impl FnOnce(&Memory, Object, Object, Object, Object, Object)) {
        with_tooltip(|m, owner, holder, node, page| {
            let texture = Object::new(8).u64(0, 1);
            let node = node
                .u8(TextTexture::ACTIVE, 1)
                .u8(TextTexture::RECOMPOSE, 1)
                .u64(TextTexture::TEXTURE, texture.at() as u64)
                .i32(TextTexture::SIZE, 170)
                .i32(TextTexture::SIZE + 4, 144)
                .i32(SAVED_WIDTH, 360);
            holder.set(GuiElement::VISIBLE, &[1]);
            run(m, owner, holder, node, page, texture);
        });
    }

    #[test]
    fn only_the_same_selected_text_can_keep_an_active_tooltips_pixels() {
        with_active_tooltip(|m, owner, holder, node, page, texture| {
            let cached = |text: &[u8]| check(m, holder.at(), text, Some(owner.at())).unwrap().ready();
            for example in
                ["Debase Currency gives §Y172§W¤,", "Monthly Production Income: §G+0.03§!¤", "No Rival selected.\n--------------\n§G-33.0%§!£dip  cost"]
            {
                let text = game_text::from_str(example);
                owner.set(CACHED_TEXT, &(text.as_ptr() as usize).to_le_bytes());
                owner.set(CACHED_TEXT + game_string::SIZE, &text.len().to_le_bytes());
                owner.set(CACHED_TEXT + game_string::CAPACITY, &text.len().to_le_bytes());
                assert!(cached(&text));
                assert!(!check(m, holder.at(), &text, None).unwrap().ready());
                let mut changed = text.clone();
                changed[0] = b'X';
                assert!(!cached(&changed));
                changed.extend_from_slice(b"\n--------------\nmore");
                assert!(!cached(&changed));
                for (object, offset) in [
                    (&holder, GuiElement::VISIBLE),
                    (&node, TextTexture::ACTIVE),
                    (&node, TextTexture::SIZE),
                    (&node, TextTexture::SIZE + 4),
                    (&node, SAVED_WIDTH),
                    (&holder, PADDING),
                    (&node, TextTexture::FONT_NAME),
                    (&page, 0),
                    (&texture, 0),
                ] {
                    let original = m.u8(object.at() + offset).unwrap();
                    object.set(offset, &[u8::from(original == 0)]);
                    assert!(!cached(&text), "{offset:#x}");
                    object.set(offset, &[original]);
                }
                assert!(cached(&text));
            }
        });
    }

    #[test]
    fn a_tooltip_needs_the_named_font_and_only_the_text_it_can_draw_now() {
        with_tooltip(|m, owner, holder, node, page| {
            let can_show = |text: &[u8]| super::holder(m, owner.at()).unwrap().is_some_and(|holder| check(m, holder, text, None).unwrap().ready());
            assert!(can_show(b"England"));
            let text = game_text::from_str("§YEngland§!");
            assert!(can_show(&text));
            for delayed in ["@ENG", "§?unknown§!", "缺字", "£gold£"] {
                let expanded = game_text::from_str(&format!("§YEngland§!\n--------------\n{delayed}"));
                assert!(!can_show(&expanded));
                assert!(can_show(&text));
            }
            node.set(TextTexture::RECOMPOSE, &[1]);
            assert!(!can_show(&text));
            node.set(TextTexture::ACTIVE, &[1]);
            assert!(can_show(&text));
            page.set(0, &0usize.to_le_bytes());
            assert!(!can_show(&text));
            page.set(0, &1usize.to_le_bytes());
            holder.set(FONT_NAME, b"vic_19");
            assert!(!can_show(&text));
            holder.set(FONT_NAME, b"vic_18");
            holder.set(GuiElement::DEAD, &[1]);
            assert_eq!(super::holder(m, owner.at()).unwrap(), None);
        });
    }

    #[test]
    fn local_preparation_blocks_unready_flags_or_icons_on_l1_and_allows_safe_ascii_simultaneous_first_show() {
        with_tooltip(|m, _owner, holder, _node, _page| {
            // 1. Simultaneously due main + delayed text containing unready `@FRA` / `@ENG` or a sprite
            //    MUST NOT set `ready_to_compose = true` when no published `flags::Snapshot` certifies
            //    the atlas (blocking L1 native composition from reaching `CountryManager` / `CWorld`)!
            for text in [b"@FRA".as_slice(), b"\xa3mil\xa3", b"\xa4"] {
                assert!(!prepare_local_from_result(m, holder.at(), text).unwrap().unwrap().ready_to_compose);
            }
            let with_flags_and_icon = game_text::from_str("法兰西@FRA\nShortcut: G\n--------------\nCost: 50 £mil£ with @ENG");
            let blocked_prep = prepare_local_from_result(m, holder.at(), &with_flags_and_icon).unwrap().unwrap();
            assert_eq!(blocked_prep.flag_tags, vec![InlineFlagTag::new(*b"FRA"), InlineFlagTag::new(*b"ENG")]);
            assert_eq!(blocked_prep.line_count, 4);
            assert_eq!(blocked_prep.unicode_scalars, 3);
            assert!(!blocked_prep.ready_to_compose, "unready flag or sprite must block L1 composition");

            // 2. Simultaneously due main (with shortcut) + delayed ASCII text passes `check` and `wraps_safely`!
            let safe_first_show = game_text::from_str("Raise War Taxes\nShortcut: G\n--------------\nLasts for 2 years");
            let ready_prep = prepare_local_from_result(m, holder.at(), &safe_first_show).unwrap().unwrap();
            assert_eq!(ready_prep.line_count, 4);
            assert!(ready_prep.ready_to_compose);
        });
    }
}
