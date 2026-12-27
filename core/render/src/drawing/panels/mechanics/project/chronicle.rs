use super::*;
use eu4_harmony_core_native::{
    game_string,
    objects::gui::GuiTextBox,
    points::{GameFunction, Point},
};
use panels::development::icons;

const FIND_FONT: GameFunction<2> = GameFunction::at(0x14db3c0);
const MULTILINE_NEW: GameFunction<4> = GameFunction::at(0x1535ac0);
const MULTILINE_WRAP: GameFunction<2> = GameFunction::at(0x1538010);
const MULTILINE_FREE_LINES: GameFunction<1> = GameFunction::at(0x212b40);
const MULTILINE_DESTROY: GameFunction<1> = GameFunction::at(0x153b360);

const SHADER_NODE: usize = 0x360;
const SET_SHADER_STATE: usize = 0xa0;
const TEXTBOX_FONT: usize = 0xf0;
const TEXTBOX_WIDTH: usize = 0x110;
const RENDERER_WIDTH: usize = 0x238;

const MULTILINE_SIZE: usize = 0x110;
const MULTILINE_SET_TEXT: usize = 0xa0;
const MULTILINE_STR0: usize = 0x30;
const MULTILINE_FLAGS: usize = 0x54;
const MULTILINE_WIDTH: usize = 0x68;
const MULTILINE_HEIGHT: usize = 0x6a;
const MULTILINE_STR1: usize = 0x70;
const MULTILINE_ALIGN: usize = 0x90;
const MULTILINE_STR2: usize = 0xb8;
const MULTILINE_LINES: usize = 0xe8;
const MULTILINE_DIRTY: usize = 0x100;
const MULTILINE_ENABLED: usize = 0x101;

pub(in super::super) fn points() -> Vec<Point> {
    vec![
        Point::keep(FIND_FONT, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "Look up chronicle text box font"),
        Point::keep(MULTILINE_NEW, "33 d2 48 89 51 08 48 89 51 10 89 51 18 88 51 1c", "Construct multi-line text wrapper"),
        Point::keep(MULTILINE_WRAP, "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20 48", "Wrap chronicle paragraph to width"),
        Point::keep(MULTILINE_FREE_LINES, "48 89 5c 24 10 57 48 83 ec 20 48 8b 19 48 8b f9", "Free multi-line wrapped segments"),
        Point::keep(MULTILINE_DESTROY, "40 57 48 83 ec 20 4c 8b 05 a3 dd f1 00 48 8d 05", "Destroy multi-line text wrapper"),
    ]
}

fn set_shader(w: &WidgetPass, element: usize, active: bool) -> Result<()> {
    let node = w.call(element, SHADER_NODE, &[element])?;
    if node != 0 {
        w.set(node, SET_SHADER_STATE, &[node, if active { 1 } else { 4 }])?;
    }
    Ok(())
}

struct MultiLineGuard<'m> {
    m: &'m Memory,
    addr: usize,
}

impl Drop for MultiLineGuard<'_> {
    fn drop(&mut self) {
        let _ = MULTILINE_FREE_LINES.call(self.m, [self.addr + MULTILINE_LINES]);
        let _ = game_string::destroy_checked(self.m, self.addr + MULTILINE_STR2);
        let _ = game_string::destroy_checked(self.m, self.addr + MULTILINE_STR1);
        let _ = game_string::destroy_checked(self.m, self.addr + MULTILINE_STR0);
        let _ = MULTILINE_DESTROY.call(self.m, [self.addr]);
    }
}

#[repr(C, align(8))]
struct MultiLineStorage([u8; MULTILINE_SIZE]);

fn wrap_chronicle_lines(w: &WidgetPass, idler: usize, textbox: usize, raw: &[u8]) -> Result<Vec<Vec<u8>>> {
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    let m = w.m;
    let graphics = if idler == 0 { 0 } else { m.ptr(idler + crate::drawing::IDLER_MAP)? };
    let wrapped = if graphics != 0 && textbox != 0 {
        let font = FIND_FONT.call(m, [graphics, textbox + TEXTBOX_FONT])?;
        let renderer = m.ptr(textbox + GuiTextBox::RENDERER)?;
        let raw_width = if renderer != 0 { m.i32(renderer + RENDERER_WIDTH)? } else { m.i32(textbox + TEXTBOX_WIDTH)? };
        let width = (raw_width as i16).saturating_sub(0x28).max(40);
        let mut storage = MultiLineStorage([0; MULTILINE_SIZE]);
        let addr = storage.0.as_mut_ptr() as usize;
        MULTILINE_NEW.call(m, [addr, 0, font, 1])?;
        let _guard = MultiLineGuard { m, addr };
        m.write(addr + MULTILINE_WIDTH, &width.to_le_bytes())?;
        m.write(addr + MULTILINE_HEIGHT, &2000i16.to_le_bytes())?;
        m.write(addr + MULTILINE_FLAGS, &0u32.to_le_bytes())?;
        m.write(addr + MULTILINE_ALIGN, &[0])?;
        m.write(addr + MULTILINE_ENABLED, &[1])?;
        game_string::with_string(m, raw, |s| w.set(addr, MULTILINE_SET_TEXT, &[addr, s]))?;
        m.write(addr + MULTILINE_DIRTY, &[0])?;
        game_string::written(m, |out| {
            let ptr = MULTILINE_WRAP.call(m, [addr, out])?;
            if ptr != out && ptr != 0 {
                let bytes = game_string::read(m, ptr)?;
                unsafe { game_string::truncate(out as *mut u8, 0) };
                game_string::append_checked(m, out, &bytes)?;
            }
            std::result::Result::<(), String>::Ok(())
        })
        .map(|r| r.1)?
    } else {
        raw.to_vec()
    };

    Ok(split_preserving_colors(&wrapped))
}

fn trim_ascii(bytes: &[u8]) -> &[u8] {
    const WS: &[u8] = b" \t\r\n";
    let start = bytes.iter().position(|b| !WS.contains(b)).unwrap_or(bytes.len());
    let end = bytes[start..].iter().rposition(|b| !WS.contains(b)).map_or(start, |i| start + i + 1);
    &bytes[start..end]
}

fn split_preserving_colors(wrapped: &[u8]) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    let mut active_color: Option<[u8; 2]> = None;
    for raw_line in wrapped.split(|&b| b == b'\n') {
        let trimmed = trim_ascii(raw_line);
        let mut line = Vec::with_capacity(trimmed.len() + 2);
        if let Some(code) = active_color {
            line.extend_from_slice(&code);
        }
        line.extend_from_slice(trimmed);
        if !trimmed.is_empty() {
            lines.push(line.clone());
        }
        let mut i = line.len();
        while i > 0 {
            i -= 1;
            if line[i] == 0xa7 {
                if let Some(&tag) = line.get(i + 1) {
                    active_color = (tag != b'!').then_some([0xa7, tag]);
                }
                break;
            }
        }
    }
    lines
}

enum HistoryEntry<'a> {
    Header(&'a Row),
    Spacer,
    Line(Vec<u8>),
}

impl Pass<'_> {
    pub(super) fn triggered_modifiers(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let w = self.w;
        let at = w.listbox(root, b"modifiers_list")?;
        if at == 0 || w.m.ptr(at)? != w.m.at(classes::LIST_BOX) {
            return Ok(());
        }
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
        let list = h.lists.entry(at).or_insert_with(|| ManagedList::new(GuiListBox::from_addr(at).unwrap()));
        let rows: Vec<_> = p.rows.iter().filter(|r| r.group == Group::TriggeredModifiers).collect();
        let keys: Vec<_> = rows.iter().map(|r| r.key).collect();
        let mut textures = BTreeMap::new();
        for (live, row) in list.update(w, manager, b"modifier_entry", &keys)?.iter().zip(rows) {
            let entry = live.root.addr();
            let cond = field(&row.tips, Field::Count);
            self.label(entry, c"modifier_name", &row.name, &row.choice)?;
            self.label(entry, c"modifier_effect", &row.detail, &row.choice)?;
            self.label(entry, c"modifier_status", &row.value, cond)?;
            if let Some(bar) = w.icon(entry, c"modifier_progress")? {
                w.frame(FrameTarget::Icon(bar), i32::from(row.progress))?;
                self.tips.tip(bar.0, cond);
            }
            self.icon(entry, c"modifier_info", true, cond)?;
            if let Some(bg) = w.icon(entry, c"modifier_entry_bg")? {
                w.set(bg.0, GuiElement::ENABLE, &[bg.0, usize::from(row.selected)])?;
                set_shader(w, bg.0, row.selected)?;
                self.tips.tip(bg.0, &row.choice);
            }
            if let Some(strip) = w.icon(entry, c"modifier_strip")? {
                let id = DisplayedObjectId::from_addr(strip.0);
                if h.textures.get(&id) != Some(&row.sprite) {
                    icons::texture(w, strip.0, row.sprite.as_bytes())?;
                }
                set_shader(w, strip.0, row.selected)?;
                self.tips.tip(strip.0, &row.choice);
                textures.insert(id, row.sprite.clone());
            }
        }
        h.textures = textures;
        Ok(())
    }

    pub(super) fn country_history(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let empty = GameText::empty();
        self.label(root, c"title", &p.title, &empty)?;
        let w = self.w;
        let at = w.listbox(root, b"kings")?;
        if at == 0 || w.m.ptr(at)? != w.m.at(classes::LIST_BOX) {
            return Ok(());
        }
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };

        let probe = panels::lists::create(w, manager.addr(), b"king_entry_text")?;
        let textbox = w.find(probe.root.addr(), eu4_harmony_core_native::objects::GuiWindow::FIND_TEXT, c"text").unwrap_or(0);

        let mut items = Vec::new();
        let mut keys = Vec::new();
        let mut templates: Vec<&'static [u8]> = Vec::new();
        for (m_idx, row) in p.rows.iter().filter(|r| r.group == Group::CountryHistory).enumerate() {
            let base = (m_idx as u64) << 16;
            keys.push(base);
            templates.push(b"king_entry");
            items.push(HistoryEntry::Header(row));

            keys.push(base | 1);
            templates.push(b"king_entry2");
            items.push(HistoryEntry::Spacer);

            keys.push(base | 2);
            templates.push(b"king_entry_text");
            items.push(HistoryEntry::Line(Vec::new()));

            let lines = match wrap_chronicle_lines(w, self.idler, textbox, row.detail.as_bytes()) {
                Ok(lines) => lines,
                Err(err) => {
                    panels::lists::destroy(w.m, probe.entry.addr());
                    return Err(err);
                }
            };
            for (l_idx, line) in lines.into_iter().take(4096).enumerate() {
                if keys.len() >= 4090 {
                    break;
                }
                keys.push(base | (3 + l_idx as u64));
                templates.push(b"king_entry_text");
                items.push(HistoryEntry::Line(line));
            }
            if keys.len() >= 4090 {
                break;
            }
        }
        panels::lists::destroy(w.m, probe.entry.addr());

        let list = h.lists.entry(at).or_insert_with(|| ManagedList::new(GuiListBox::from_addr(at).unwrap()));
        let live = list.update_with_template(w, manager, &keys, |i| templates[i], |_, _| Ok(()))?;
        for (managed, item) in live.iter().zip(items) {
            let entry = managed.root.addr();
            match item {
                HistoryEntry::Header(row) => {
                    if let Some(name) = w.row_label(entry, c"name")? {
                        w.text(name, row.name.as_bytes())?;
                    }
                    if let Some(start) = w.row_label(entry, c"Date")? {
                        w.text(start, row.value.as_bytes())?;
                    }
                    if let Some(end) = w.row_label(entry, c"EndDate")? {
                        w.text(end, row.rank.as_bytes())?;
                    }
                }
                HistoryEntry::Spacer => {}
                HistoryEntry::Line(bytes) => {
                    if let Some(text) = w.row_label(entry, c"text")? {
                        w.text(text, &bytes)?;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_chronicle_lines_carry_active_color_codes_and_drop_blank_lines() {
        let input = b"\xa7Y1444.11.11:\xa7W Took the throne\n   \nStill white\xa7!\nPlain";
        let lines = split_preserving_colors(input);
        assert_eq!(lines, vec![b"\xa7Y1444.11.11:\xa7W Took the throne".to_vec(), b"\xa7WStill white\xa7!".to_vec(), b"Plain".to_vec()]);
    }
}
