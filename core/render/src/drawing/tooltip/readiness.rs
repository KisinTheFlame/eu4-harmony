//! Check the selected tooltip and any label that Show can recompose.
//! The GUI owns the editor, glyph uploads and texture recording.
use super::{TOOLTIPS_WINDOW, WINDOW_GUI};
use crate::drawing::{
    flags,
    resources::{self, Readiness},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{BitmapFont, GuiEditor, GuiElement, TextTexture},
    points::{GameFunction, Point},
};

use eu4_harmony_core_text::unicode::caption_font;

pub(super) use eu4_harmony_core_native::objects::gui::classes::{TOOLTIP_HOLDER as HOLDER, TOOLTIP_OWNER as OWNER};
pub(super) const CACHED_TEXT: usize = eu4_harmony_core_native::objects::gui::TooltipOwner::CACHED_TEXT;
const GRAPHICS: usize = 0xc8;
const FONT_NAME: usize = 0x100;
const WIDTH: usize = 0x140;
const PADDING: usize = 0x144;
const FONT: usize = 0x1e8;
const MEASURE: GameFunction<4> = GameFunction::at(BitmapFont::GET_WIDTH_FN);
const NATIVE_EDITOR_LIMIT: usize = 1_000_000;
const EDITOR_LIMIT: usize = 32 * 1024;
const SAVED_WIDTH: usize = 0x218;
const SAVED_PADDING: usize = 0x21c;

pub(super) fn points() -> Vec<Point> {
    vec![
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
        Point::keep(0x1415eb4, "c7 45 70 40 42 0f 00 66 c7 45 74 01 01", "tooltip editor byte limit and formatting").uses(&[NATIVE_EDITOR_LIMIT]),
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

fn valid_text(bytes: &[u8]) -> bool {
    bytes.len() <= EDITOR_LIMIT && !bytes.contains(&0)
}

fn editor_width(m: &Memory, holder: usize) -> Result<i32> {
    Ok(i32::from(m.u16(holder + WIDTH)?) - 3 * i32::from(m.u16(holder + PADDING)?))
}

/// Check the final selection, including any shortcut and delayed separator.
pub(super) fn check(m: &Memory, holder: usize, text: &[u8], cached_owner: Option<usize>) -> Result<Readiness> {
    check_with(m, holder, text, cached_owner, resources::tooltip)
}

fn check_with(m: &Memory, holder: usize, text: &[u8], cached_owner: Option<usize>, mut prepare: impl FnMut(usize, &[u8]) -> Readiness) -> Result<Readiness> {
    let node = m.ptr(holder + WINDOW_GUI)?;
    if node == 0 || !valid_text(text) || m.u8(node + TextTexture::FORMATTING)? == 0 || editor_width(m, holder)? <= 0 {
        return Ok(Readiness::Native);
    }
    let Some(tooltip_font) = font(m, holder)? else { return Ok(Readiness::Native) };
    let active = m.u8(node + TextTexture::ACTIVE)? != 0;
    let saved_font = || -> Result<Option<usize>> {
        let graphics = m.ptr(node + TextTexture::GRAPHICS)?;
        if graphics == 0 || graphics != m.ptr(holder + GRAPHICS)? {
            return Ok(None);
        }
        caption_font(m, graphics, node + TextTexture::FONT_NAME)
    };
    if let Some(owner) = cached_owner {
        if active
            && !text.is_empty()
            && m.u8(holder + GuiElement::VISIBLE)? != 0
            && m.u16(holder + WIDTH)? == m.u16(node + SAVED_WIDTH)?
            && m.u64(holder + PADDING)? == m.u64(node + SAVED_PADDING)?
            && m.i32(node + TextTexture::SIZE)? > 0
            && m.i32(node + TextTexture::SIZE + 4)? > 0
            && resources::texture_ready(m, node + TextTexture::TEXTURE)?
            && saved_font()? == Some(tooltip_font)
            && game_string::read(m, owner + CACHED_TEXT)? == text
        {
            return Ok(Readiness::Ready);
        }
    }
    if crate::d3d9::stream::full() || !flags::composition_active() {
        return Ok(Readiness::Pending);
    }
    let hidden = if !active && m.u8(node + TextTexture::RECOMPOSE)? != 0 {
        let Some(saved) = saved_font()?.filter(|&font| font != 0) else { return Ok(Readiness::Native) };
        let label = node + TextTexture::LABEL;
        if m.u64(label + game_string::SIZE)? > EDITOR_LIMIT as u64 {
            return Ok(Readiness::Native);
        }
        let bytes = game_string::read(m, label)?;
        if !valid_text(&bytes) {
            return Ok(Readiness::Native);
        }
        Some((saved, bytes))
    } else {
        None
    };
    let selected = prepare(tooltip_font, text);
    if let Some((saved, bytes)) = hidden {
        let status = prepare(saved, &bytes);
        if !status.ready() {
            return Ok(status);
        }
    }
    if crate::d3d9::stream::full() {
        return Ok(Readiness::Pending);
    }
    Ok(selected)
}

#[cfg(test)]
pub(super) use tests::with_active_tooltip;

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        game_text,
        objects::{GraphicsContext, TextureEntry, TextureManager},
        test_image::{Image, Object},
    };

    fn with_tooltip(run: impl FnOnce(&Memory, Object, Object, Object, Object)) {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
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
        let owner = Object::new(super::super::published::ELAPSED + 4).u64(0, m.at(OWNER) as u64).u64(TOOLTIPS_WINDOW, holder.at() as u64);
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
    fn uncached_text_requires_a_flag_frame_and_accepts_formatted_long_words() {
        with_tooltip(|m, owner, holder, node, page| {
            let status = |text: &[u8]| check(m, holder.at(), text, None).unwrap();
            assert_eq!(status(b"England"), Readiness::Pending);
            let _guard = flags::activate(&flags::Snapshot::default(), false);
            holder.set(WIDTH, &1u16.to_le_bytes());
            let text = game_text::from_str("§YEngland§!\n--------------\n@ENG£gold£¤{dd}$}\té");
            assert!(status(&text).ready());
            holder.set(PADDING, &1u16.to_le_bytes());
            assert_eq!(status(&text), Readiness::Native);
            holder.set(PADDING, &0u16.to_le_bytes());
            node.set(TextTexture::FORMATTING, &[0]);
            assert_eq!(status(&text), Readiness::Native);
            node.set(TextTexture::FORMATTING, &[1]);
            assert!(status(&vec![b'a'; EDITOR_LIMIT]).ready());
            assert_eq!(status(&vec![b'a'; EDITOR_LIMIT + 1]), Readiness::Native);
            assert_eq!(status(b"a\0b"), Readiness::Native);
            page.set(0, &0usize.to_le_bytes());
            assert!(!status(&text).ready());
            page.set(0, &1usize.to_le_bytes());
            holder.set(FONT_NAME, b"vic_19");
            assert!(!status(&text).ready());
            holder.set(GuiElement::DEAD, &[1]);
            assert_eq!(super::holder(m, owner.at()).unwrap(), None);
        });
    }

    #[test]
    fn an_upload_in_either_font_keeps_the_selection_pending() {
        with_tooltip(|m, _, holder, node, _| {
            let _guard = flags::activate_for_input(&flags::Snapshot::default());
            let graphics = m.ptr(holder.at() + GRAPHICS).unwrap();
            let visible = m.ptr(holder.at() + FONT).unwrap();
            let saved = Object::new(BitmapFont::PAGE_INDEX + 4)
                .u64(0, m.at(BitmapFont::GAME_CLASS) as u64)
                .u64(BitmapFont::CONTEXT, graphics as u64)
                .string(BitmapFont::NAME, "vic_19");
            let second = Object::new(16).u64(0, saved.at() as u64);
            let first = m.ptr(m.ptr(graphics + 0xe0).unwrap()).unwrap();
            m.write(first + 8, &second.at().to_le_bytes()).unwrap();
            node.set(TextTexture::RECOMPOSE, &[1]);
            node.set(TextTexture::FONT_NAME, b"vic_19");
            node.set(TextTexture::LABEL, "あx".as_bytes());
            let selected = game_text::from_str("@ENG£adm£中");
            for busy in [visible, saved.at(), 0] {
                let mut checked = Vec::new();
                let result = check_with(m, holder.at(), &selected, None, |font, text| {
                    checked.push((font, text.to_vec()));
                    if font == busy {
                        Readiness::Pending
                    } else {
                        Readiness::Ready
                    }
                })
                .unwrap();
                assert_eq!(checked, [(visible, selected.clone()), (saved.at(), "あx".as_bytes().to_vec())]);
                assert_eq!(result.ready(), busy == 0);
            }
        });
    }

    #[test]
    fn show_checks_the_saved_label_only_when_it_can_recompose() {
        with_tooltip(|m, _, holder, node, _| {
            let _guard = flags::activate_for_input(&flags::Snapshot::default());
            let ready = |text: &[u8]| check(m, holder.at(), text, None).unwrap().ready();
            let text = b"@FRA\xa3adm\xa3";
            node.set(TextTexture::RECOMPOSE, &[1]);
            assert!(ready(text));
            node.set(TextTexture::FONT_NAME, b"vic_19");
            assert!(!ready(text));
            node.set(TextTexture::FONT_NAME, b"vic_18");
            node.set(TextTexture::LABEL, b"a\0bc");
            assert!(!ready(text));
            node.set(TextTexture::LABEL, "中x".as_bytes());
            assert!(!ready(text));
            node.set(TextTexture::ACTIVE, &[1]);
            assert!(ready(text));
            assert!(!ready("中x".as_bytes()));
            node.set(TextTexture::ACTIVE, &[0]);
            node.set(TextTexture::LABEL + game_string::SIZE, &(EDITOR_LIMIT + 1).to_le_bytes());
            assert!(!ready(text));
            node.set(TextTexture::RECOMPOSE, &[0]);
            assert!(ready(text));
        });
    }
}
