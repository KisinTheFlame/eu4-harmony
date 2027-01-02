//! The editor and the caption compositor both fit formatted game text.
//! A button's composition can disable formatting even though fitting cannot.
//! Never infer support for an editor code from the button path or vice versa.
use super::{flags, report, Batch, Readiness};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{game_text, memory::Memory, objects::TextTexture, points::Point};
use eu4_harmony_core_text::unicode::{
    caption_bytes, caption_font, caption_glyphs, formatted_scalars, prepare_glyph, tooltip_glyphs, CaptionGlyph, GlyphRequest,
};

const FONT_COLORS: usize = 0x980;
const GLOBAL_COLORS: usize = 0x2358a60;
// 0x15a0447 triples the byte index, doubles it and then scales by eight.
const COLOR_SIZE: usize = 3 * 2 * 8;
const COLOR: u8 = 0xa7;

pub(super) fn points() -> Vec<Point> {
    vec![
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

/// 0x15a0410 reports a missing color to the log on its first use. Both
/// tables use the color marker itself as the missing-entry sentinel.
fn color_ready(m: &Memory, font: usize, code: u8, silent: impl FnOnce(u8) -> bool) -> Result<bool> {
    let offset = usize::from(code) * COLOR_SIZE;
    Ok(code == b'!'
        || (code.is_ascii_alphanumeric() && (m.u8(font + FONT_COLORS + offset)? != COLOR || m.u8(m.at(GLOBAL_COLORS) + offset)? != COLOR || silent(code))))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Button { formatted: bool },
    Editor,
}

/// Icon width alone can load a sprite. Validate the entire byte sequence
/// and its exact atlas references before requesting even one glyph.
fn inspect(
    m: &Memory,
    font: usize,
    layout: Layout,
    text: &[u8],
    missing: &mut Batch<GlyphRequest>,
    mut flag: impl FnMut([u8; 3]) -> Result<bool>,
) -> Result<Readiness> {
    if layout != Layout::Editor && text.is_empty() {
        return Ok(Readiness::Native);
    }
    let mut bytes = text;
    let mut non_ascii = false;
    while let Some((&first, rest)) = bytes.split_first() {
        bytes = match first {
            COLOR if layout == Layout::Editor => match rest.split_first() {
                Some((&code, tail)) if color_ready(m, font, code, |c| crate::drawing::HOOKS.get().is_some_and(|h| (h.missing_color_is_silent)(c)))? => tail,
                _ => return Ok(Readiness::Native),
            },
            b'@' => {
                let Some((tag, tail)) = rest.split_first_chunk::<3>() else { return Ok(Readiness::Native) };
                if matches!(layout, Layout::Button { formatted: false }) || !tag.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') || !flag(*tag)? {
                    return Ok(Readiness::Native);
                }
                tail
            }
            0xa3 | 0xa4 | b'{' | b'}' | b'$' => return Ok(Readiness::Native),
            byte if byte.is_ascii_alphanumeric() || b" .,-+()".contains(&byte) => rest,
            byte if layout == Layout::Editor && (byte.is_ascii_graphic() || matches!(byte, b'\n' | b'\r')) => rest,
            _ => {
                let width = game_text::len_at(bytes, 0);
                if width == 1 {
                    return Ok(Readiness::Native);
                }
                non_ascii = true;
                &bytes[width..]
            }
        };
    }
    if !non_ascii {
        return Ok(Readiness::Ready);
    }
    // The only accepted single-byte non-ASCII token is the color marker.
    // Inspect the other characters under a single try-read of the font.
    let scalars = game_text::chars(text).filter_map(|(c, span)| (span.len() > 1).then_some(c));
    Ok(match caption_glyphs(font, scalars, |key| missing.request(key)) {
        CaptionGlyph::Ready => Readiness::Ready,
        CaptionGlyph::Busy | CaptionGlyph::Missing => Readiness::Pending,
        CaptionGlyph::InvalidFont | CaptionGlyph::Unsupported => Readiness::Native,
    })
}

/// Check every key before layout, even those fitting might elide. Keep a
/// declined event in the native queue. Its hit cannot be replayed later.
pub fn caption(m: &Memory, node: usize) -> Result<Readiness> {
    let graphics = m.ptr(node + TextTexture::GRAPHICS)?;
    if graphics == 0 {
        return Ok(Readiness::Native);
    }
    let mut text = [0; 256];
    let Some(label) = caption_bytes(m, node + TextTexture::LABEL, &mut text)? else { return Ok(Readiness::Native) };
    let Some(font) = caption_font(m, graphics, node + TextTexture::FONT_NAME)? else { return Ok(Readiness::Native) };
    let formatted = m.u8(node + TextTexture::FORMATTING)? != 0;
    let mut missing = Batch::new();
    let status = inspect(m, font, Layout::Button { formatted }, label, &mut missing, |tag| flags::caption_flag_ready(m, font, tag))?;
    if status == Readiness::Pending {
        report(missing);
    }
    Ok(status)
}

/// The editor keeps formatting intact and the font resolves flags against
/// the active frame. Only multibyte glyphs can need a page upload here.
pub(in crate::drawing) fn tooltip(font: usize, text: &[u8]) -> Readiness {
    let mut scalars = formatted_scalars(text).peekable();
    if scalars.peek().is_none() {
        return Readiness::Ready;
    }
    let mut missing = Batch::new();
    let status = tooltip_glyphs(font, scalars, |req| missing.request(req));
    if missing.pending.is_empty() {
        return glyph_status(status);
    }
    // The probe holds the table read lock. Upload only after it returns,
    // then check again for placements awaiting the drawing thread.
    for req in missing.pending {
        if crate::d3d9::stream::full() {
            return Readiness::Pending;
        }
        match prepare_glyph(req, crate::d3d9::stream::full) {
            CaptionGlyph::Ready => {
                missing.seen.remove(&req);
            }
            // No face or no possible page growth. Keep this key for the
            // game's missing-character display and prepare the rest.
            CaptionGlyph::Unsupported => {}
            other => return glyph_status(other),
        }
    }
    let mut outstanding = false;
    let status = tooltip_glyphs(font, formatted_scalars(text), |req| outstanding |= !missing.seen.contains(&req));
    if status == CaptionGlyph::Missing && !outstanding {
        Readiness::Ready
    } else {
        glyph_status(status)
    }
}

fn glyph_status(status: CaptionGlyph) -> Readiness {
    match status {
        // A bitmap page cannot grow. Its own missing-character glyph
        // still lets the rest of the tooltip appear.
        CaptionGlyph::Ready | CaptionGlyph::Unsupported => Readiness::Ready,
        CaptionGlyph::Busy | CaptionGlyph::Missing => Readiness::Pending,
        CaptionGlyph::InvalidFont => Readiness::Native,
    }
}

pub(super) fn predict<'a>(
    m: &Memory,
    flags: &flags::Snapshot,
    titles: impl Iterator<Item = &'a [u8]>,
    font: impl FnOnce() -> Result<Option<usize>>,
    work: &mut Batch<GlyphRequest>,
    time_left: impl Fn() -> bool,
) -> Result<()> {
    let mut remaining = 1024usize;
    let mut labels = titles
        .take_while(|_| time_left())
        .filter(|label| {
            let Some(left) = remaining.checked_sub(label.len()) else { return false };
            remaining = left;
            !label.is_ascii()
        })
        .peekable();
    if labels.peek().is_none() || !time_left() {
        return Ok(());
    }
    let Some(font) = font()? else { return Ok(()) };
    for label in labels {
        if !time_left() {
            break;
        }
        let mut missing = Batch::new();
        if inspect(m, font, Layout::Editor, label, &mut missing, |tag| flags.caption_flag_ready(m, font, tag))? == Readiness::Pending {
            work.merge(missing);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn tooltip_glyphs_ignore_codes_and_sprite_names_but_keep_every_visible_script() {
        let codes = game_text::from_str("§Y@ENG§!£名前£¤{dd}$}\t\r\né ß € £dip ");
        assert_eq!(tooltip(0, &codes), Readiness::Ready);
        // Adjacent 1252 bytes can form one valid multibyte character.
        assert_eq!(formatted_scalars(&game_text::from_str("ß€")).collect::<String>(), "\u{7c0}");
        let mut mixed = codes;
        mixed.extend(game_text::from_str("称あ한£icon\nЖ😀@TAG中"));
        assert_eq!(formatted_scalars(&mixed).collect::<String>(), "称あ한Ж😀中");
        assert_eq!(tooltip(0, &mixed), Readiness::Native);
        assert_eq!(glyph_status(CaptionGlyph::Busy), Readiness::Pending);
        assert_eq!(glyph_status(CaptionGlyph::Missing), Readiness::Pending);
        assert_eq!(glyph_status(CaptionGlyph::Unsupported), Readiness::Ready);
    }

    #[test]
    fn prediction_skips_oversized_labels_whole_and_bounds_font_work() {
        let m = Memory { base: 0 };
        let flags = flags::Snapshot::default();
        let mut work = Batch::new();
        let whole = [b'x'; 1024];
        let oversized = [b'x'; 1025];
        let chinese = "中".as_bytes();
        let labels = [whole.as_slice(), chinese];
        predict(&m, &flags, labels.into_iter(), || panic!("past the scan limit"), &mut work, || true).unwrap();
        let labels = [oversized.as_slice(), chinese, chinese];
        predict(&m, &flags, labels.into_iter(), || panic!("past the deadline"), &mut work, || false).unwrap();
        let mut lookups = 0;
        predict(
            &m,
            &flags,
            labels.into_iter(),
            || {
                lookups += 1;
                Ok(None)
            },
            &mut work,
            || true,
        )
        .unwrap();
        assert_eq!(lookups, 1);
        assert!(work.pending.is_empty());
    }

    #[test]
    fn only_whole_game_codes_and_available_flags_reach_layout() {
        let m = Memory { base: 0 };
        let font = Object::new(FONT_COLORS + 256 * COLOR_SIZE);
        let check = |label: &str| {
            inspect(&m, font.at(), Layout::Editor, &game_text::from_str(label), &mut Batch::new(), |tag| Ok(matches!(&tag, b"ENG" | b"C00"))).unwrap().ready()
        };
        for text in ["", "§YYou have a free Advisor Slot§!", "§R-1.5%§!\n§G+2§!", "§W@ENG@C00§!"] {
            assert!(check(text), "{text:?}");
        }
        for text in ["§", "§@ENG", "A\0@ENG", "@", "@EN", "@E\nG", "@ENG@FRA", "£gold£", "¤", "{1}", "$KEY$", "大"] {
            assert!(!check(text), "{text:?}");
        }
    }

    #[test]
    fn flags_are_exact_three_byte_keys_between_whole_plain_runs() {
        let m = Memory { base: 0 };
        let supported = |s: &[u8], formatted: bool| inspect(&m, 0, Layout::Button { formatted }, s, &mut Batch::new(), known).unwrap().ready();
        fn known(letters: [u8; 3]) -> Result<bool> {
            Ok(matches!(&letters, b"ENG" | b"C00" | b"k_s"))
        }
        assert!(!supported(b"@ENG", false));
        assert!(supported(b"Pick", false));
        for text in ["Pick", "@ENG", "@C00@ENG", "The @k_s (1)", "@ENGPick"] {
            assert!(supported(text.as_bytes(), true), "{text:?}");
        }
        for text in ["", "@", "@E", "@EN", "@E@ENG", "@EN@", "@ENG@", "@ENG@eng", "@ENG@BAD", "§Y@ENG", "@ENG£x£", "@ENG中"] {
            assert!(!supported(text.as_bytes(), true), "{text:?}");
        }
        assert!(!supported(b"@\x93AB", true));
        assert!(!supported(b"@{1}", true));
    }

    #[test]
    fn either_table_or_a_silent_fallback_can_supply_a_color() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let font = Object::new(FONT_COLORS + 256 * COLOR_SIZE);
        let missing = usize::from(b'D') * COLOR_SIZE;
        assert!(color_ready(m, font.at(), b'D', |_| false).unwrap());
        font.set(FONT_COLORS + missing, &[COLOR]);
        image.i32(GLOBAL_COLORS + missing, 0);
        assert!(color_ready(m, font.at(), b'D', |_| false).unwrap());
        image.i32(GLOBAL_COLORS + missing, i32::from(COLOR));
        assert!(!color_ready(m, font.at(), b'D', |_| false).unwrap());
        assert!(color_ready(m, font.at(), b'D', |code| code == b'D').unwrap());
        assert!(!color_ready(m, font.at(), b'@', |_| true).unwrap());
    }
}
