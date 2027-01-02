use super::*;

use eu4_harmony_core_native::{game_heap, objects::GuiTextBox};
use panels::widgets::Icon;
const PROJECT_SPRITE: usize = 0x2b0;
const LEDGER_IMAGE: usize = 0x2a8;
const REFIT: usize = 0x300;
const LEDGER_STATE: usize = 0x1b0;
const VIEW_SIZE: usize = 0x488;
use crate::widgets::IMAGE_SIZE;
static FALLBACK: CheckedCall<2> = CheckedCall::direct(0x8efe86, "e8 f5 f6 be 00", "Leader modifier fallback");
static IMAGE: CheckedCall<5> = CheckedCall::direct(0x8efeb0, "e8 8b 89 c6 00", "Leader modifier graphic");
use crate::host::LedgerSearch;
use eu4_harmony_core_base::lang;
use eu4_harmony_core_native::{containers, objects::GuiEditBox, points::GameFunction};

use eu4_harmony_core_domain::builders::{Cell, Ledger};
use eu4_harmony_core_native::points::CheckedCall;
const INDEX: usize = 0x48;
pub(super) const DIRTY: usize = 0x4c;
const BOOKMARKS: usize = 0x68;
const BOOKMARK_STRIDE: usize = 0x30;
const BOOKMARK_OPEN: usize = 0x28;
const REBUILD_INDEX: GameFunction<1> = GameFunction::at(0x118b090);
const PAGES: usize = 0x50;
const STRIDE: usize = 0xb0;
const COLUMNS: usize = 0x50;
pub(super) const EDIT_TEXT: usize = 0x98;
pub(super) use panels::widgets::LABEL_POS;
const HEADER_POS: usize = 0x288;
pub(super) const LABEL: GameFunction<3> = GameFunction::at(0x117b080);
const HEADER: GameFunction<5> = GameFunction::at(0x117b430);
pub(super) const TEXT_ALIGN: usize = 0x194;
pub(super) const RENDER_ALIGN: usize = 0x244;
const RIGHT_MARGIN: usize = 0x233e838;
const BASELINE: usize = 0x233e83c;
const SHIELDS_SIZE: usize = 0xd0;
const SHIELDS_POS: usize = 0x2d8;
static SHIELDS: CheckedCall<2> = CheckedCall::direct(0x118e7c8, "e8 33 cb fe ff", "Find or create an overlapping ledger column");
const SEND_BACK: usize = 0x108;
static BACKGROUND: CheckedCall<4> = CheckedCall::direct(0x118efe0, "e8 db c6 3b 00", "Create ledger viewer highlight");
pub(super) static LABEL_WIDTH: CheckedCall<2> = CheckedCall::direct(0x118fdfb, "e8 d0 b3 39 00", "Set the width of a ledger label");
static WIDTH: CheckedCall<2> = CheckedCall::direct(0x118d41a, "e8 01 2f f3 ff", "Ledger list size");
pub(super) fn points() -> Vec<Point> {
    vec![
        FALLBACK.point(),
        IMAGE.point(),
        Point::keep(0x118f202, "ff 90 b0 02 00 00", "Ledger project icon").uses(&[PROJECT_SPRITE]),
        Point::keep(0x118f533, "4c 8b 81 a8 02 00 00", "Set ledger trait image").uses(&[LEDGER_IMAGE]),
        Point::keep(0x118f546, "ff 92 00 03 00 00", "Fit ledger trait image").uses(&[REFIT]),
        Point::keep(0x118f0a4, "4c 8b 81 b0 01 00 00", "Set ledger building state").uses(&[LEDGER_STATE]),
        Point::keep(0x8efe8b, "48 8b 8b 88 04 00 00", "Leader graphic viewport").uses(&[VIEW_SIZE]),
        Point::keep(0x8efe39, "b9 20 02 00 00", "Leader graphic buffer").uses(&[IMAGE_SIZE]),
        Point::keep(
            0x119888f,
            "49 8b 4d 38 48 8b 01 48 8d 15 13 c1 bc 00 ff 90 b8 00 00 00 48 8d 88 c8 00 00 00 48 8b 01 ff 90 98 00 00 00",
            "Ledger country name filter",
        )
        .uses(&[0x38, GuiWindow::FIND_EDIT_BOX, GuiEditBox::EDITOR, EDIT_TEXT]),
        Point::keep(0x118c1ac, "8b 41 48 4c 69 f0 b0 00 00 00 4c 03 71 50 80 79 4c 00", "Current ledger page").uses(&[INDEX, STRIDE, PAGES, DIRTY]),
        Point::keep(0x118c0b2, "4d 8b 4e 68 49 8b 4e 70", "Ledger bookmark vector").uses(&[BOOKMARKS, BOOKMARKS + 8]),
        Point::keep(0x118c0dd, "4b 8d 14 40 48 c1 e2 04 48 83 c2 08 49 03 d1", "Ledger bookmark key after three sixteen-byte units per bookmark").uses(&[8]),
        Point::keep(0x118ad83, "89 4f 10", "Ledger bookmark destination").uses(&[0x10]),
        Point::keep(REBUILD_INDEX, "48 8b c4 48 89 48 08 55 53 56 57 41 54 41 55 41 56 41 57", "Rebuild ledger index list"),
        Point::keep(0x119361e, "41 80 7c ca 28 00 0f 94 c0 41 88 44 ca 28", "Toggle ledger index bookmark").uses(&[BOOKMARK_OPEN]),
        Point::keep(0x118c33e, "41 8b 8e a8 00 00 00", "Ledger layout").uses(&[0xa8]),
        Point::keep(0x118c290, "41 80 be ac 00 00 00 00", "Show ledger filters").uses(&[0xac]),
        Point::keep(0x118d439, "49 8b 56 18", "Ledger row provider").uses(&[0x18]),
        Point::keep(0x118d4d9, "4d 8b 56 08", "Ledger column provider").uses(&[8]),
        Point::keep(0x118d160, "49 8d 56 30", "Ledger title").uses(&[0x30]),
        Point::keep(0x118d392, "4d 8d 7e 50 4c 89 7d 78 4d 8b 0f 4d 8b 47 08 4d 2b c1", "Ledger column vector").uses(&[COLUMNS, 8]),
        Point::keep(0x118d3c9, "41 8b 44 c9 40 85 c0 7e 02 03 f8 41 8b 44 c9 44", "Relative and absolute column widths").uses(&[0x40, 0x44]),
        Point::keep(LABEL, "48 89 5c 24 18 48 89 7c 24 20", "Find or create ledger cell"),
        Point::keep(HEADER, "48 89 5c 24 08 44 89 44 24 18", "Find or create sort control"),
        Point::keep(0x118d9b4, "48 8b 06 44 89 a5 d8 02 00 00 89 9d dc 02 00 00 48 8d 95 d8 02 00 00 48 8b ce ff 90 60 02 00 00", "Position ledger text")
            .uses(&[LABEL_POS]),
        Point::keep(0x118ff3d, "48 8b ce ff 90 88 02 00 00", "Position ledger button").uses(&[HEADER_POS]),
        WIDTH.point(),
        LABEL_WIDTH.point(),
        BACKGROUND.point(),
        SHIELDS.point(),
        Point::keep(0x118e828, "49 89 84 24 d0 00 00 00", "Overlapping ledger column size").uses(&[SHIELDS_SIZE]),
        Point::keep(0x118e851, "ff 90 d8 02 00 00", "Position overlapping ledger column").uses(&[SHIELDS_POS]),
        Point::keep(0x118efee, "ff 92 08 01 00 00", "Send viewer highlight behind cells").uses(&[SEND_BACK]),
        Point::keep(0x118dea2, "2b 05 90 09 1b 01", "Right-aligned ledger margin").uses(&[RIGHT_MARGIN]),
        Point::keep(0x118f6f7, "03 05 3f f1 1a 01", "Ledger vertical alignment adjustment").uses(&[BASELINE]),
        Point::keep(0x118ff7f, "89 8f 94 01 00 00 48 8b 87 18 01 00 00 89 88 44 02 00 00", "Ledger label alignment").uses(&[
            TEXT_ALIGN,
            GuiTextBox::RENDERER,
            RENDER_ALIGN,
        ]),
        Point::keep(0x118ffab, "ff 90 d0 02 00 00", "Ledger sort button size").uses(&[panels::widgets::ICON_SIZE]),
        Point::keep(0x118d29e, "ff 90 90 00 00 00 48 8b 03 48 8b cb ff 50 40", "Reopen only the ledger row root").uses(&[GuiWindow::SHOW_ROOT]),
        Point::keep(0x11922f4, "49 8b 4e 70 49 2b 4e 68 48 c1 f9 06", "Ledger pie descriptors").uses(&[0x68, 0x70]),
    ]
}
fn current(m: &Memory, h: &Host) -> Result<usize> {
    let start = m.ptr(h.owner + PAGES)?;
    let len = containers::span(start, m.ptr(h.owner + PAGES + 8)?, STRIDE, 128)?;
    let i = m.u32(h.owner + INDEX)? as usize;
    if i >= len {
        return Err("ledger page outside page definition list".into());
    }
    Ok(start + i * STRIDE)
}
fn title(m: &Memory, at: usize) -> Result<Vec<u8>> {
    let name = game_string::read(m, at)?;
    if name.is_empty() {
        return Ok(name);
    }
    let key = CString::new(name).map_err(|_| "ledger localisation key")?;
    game_string::localized(m, key.as_ptr() as usize)
}
pub(super) fn adjacent(index: usize, count: usize, next: bool) -> usize {
    if next {
        (index + 1) % count
    } else {
        (index + count - 1) % count
    }
}
pub(super) fn navigate(m: &Memory, h: &Host, from: usize, to: usize) -> Result<()> {
    let start = m.ptr(h.owner + PAGES)?;
    let count = containers::span(start, m.ptr(h.owner + PAGES + 8)?, STRIDE, 128)?;
    if from == m.u32(h.owner + INDEX)? as usize && to < count {
        m.write(h.owner + INDEX, &(to as u32).to_ne_bytes())?;
        m.write(h.owner + DIRTY, &[1])?;
    }
    Ok(())
}
pub(super) fn toggle_bookmark(m: &Memory, h: &Host, idx: usize) -> Result<()> {
    let bookmarks = m.ptr(h.owner + BOOKMARKS)?;
    let length = containers::span(bookmarks, m.ptr(h.owner + BOOKMARKS + 8)?, BOOKMARK_STRIDE, 128)?;
    if idx < length {
        let open_at = bookmarks + idx * BOOKMARK_STRIDE + BOOKMARK_OPEN;
        let next = u8::from(m.u8(open_at)? == 0);
        m.write(open_at, &[next])?;
        REBUILD_INDEX.call(m, [h.owner])?;
    }
    Ok(())
}
pub(super) fn query(p: &mut Pass, h: &Host) -> Result<Option<Query>> {
    let m = p.memory();
    let root = h.root.addr();
    let page = current(m, h)?;
    let index = m.u32(h.owner + INDEX)? as usize;
    let count = containers::span(m.ptr(h.owner + PAGES)?, m.ptr(h.owner + PAGES + 8)?, STRIDE, 128)?;

    p.local(c"close", Local::Close, TipSpec::Empty)?;
    for (button, to) in [(c"prev", adjacent(index, count, false)), (c"next", adjacent(index, count, true)), (c"index", 0)] {
        p.local(button, Local::Page(index, to), TipSpec::Empty)?;
    }
    let bookmarks = m.ptr(h.owner + BOOKMARKS)?;
    let length = containers::span(bookmarks, m.ptr(h.owner + BOOKMARKS + 8)?, BOOKMARK_STRIDE, 128)?;
    for (idx, name) in [c"bookmark_0", c"bookmark_1", c"bookmark_2", c"bookmark_3", c"bookmark_4"].into_iter().enumerate() {
        if let Some(b) = p.widgets().button(root, name)? {
            let tip = if idx < length { Some(ledger_text(title(m, bookmarks + idx * BOOKMARK_STRIDE + 8)?)?) } else { None };
            let to = m.u32(b.0 + 0x10)? as usize;
            let click = if to < count { Click::Bound(Local::Page(index, to).into()) } else { Click::Inactive };
            p.button_at(b, ButtonNode::new(name, click, tip.as_ref()), |_, _| Ok(()))?;
        }
    }
    let layout = m.u32(page + 0xa8)?;

    // The game owns these index entries and stores the navigation target on each sender.
    if let Some(index_win) = p.panel(b"ledger_index", layout == 0)?.filter(|_| layout == 0) {
        let index_win = index_win.addr();
        let list = p.widgets().listbox(index_win, b"list")?;
        if list != 0 && m.ptr(list)? == m.at(eu4_harmony_core_native::objects::gui::classes::LIST_BOX) {
            for node in containers::chain(m, m.ptr(list + GuiListBox::ROWS)?, eu4_harmony_core_native::objects::list::NEXT, 512)? {
                let interface = m.ptr(node)?;
                if interface == 0 {
                    continue;
                }
                let row_win = m.ptr(interface + eu4_harmony_core_native::objects::GuiListEntry::ENTRY_WINDOW)?;
                if row_win == 0 {
                    continue;
                }
                if let Some(b) = p.widgets().button(row_win, c"button")? {
                    let target = m.u32(b.0 + 0x10)? as usize;

                    let action = if p.widgets().row_label(row_win, c"index")?.is_some() {
                        (target < count).then_some(Local::Page(index, target))
                    } else {
                        (target < length).then_some(Local::Bookmark(target))
                    };
                    if let Some(action) = action {
                        p.button_at(b, ButtonNode::new(c"button", Click::Bound(action.into()), TipSpec::Empty), |_, _| Ok(()))?;
                    }
                }
            }
        }
    }
    p.text(c"page_number", (index + 1).to_string())?;
    p.text(c"ledger_header", title(m, page + 0x30)?)?;
    let rows = if layout == 3 { 0 } else { m.ptr(page + 0x18)?.wrapping_sub(m.base) };
    let Some(table) = crate::host().identify_table(rows, m.ptr(page + 8)?.wrapping_sub(m.base)) else { return Ok(None) };
    if table == Table::Pie {
        let count = containers::span(m.ptr(page + 0x68)?, m.ptr(page + 0x70)?, 0x40, 16)?;
        return Ok((count == 4).then_some(Query::Ledger { table, columns: 4 }));
    }
    let columns = if table.graph() { m.u32(page + 0x88)? as usize } else { containers::span(m.ptr(page + COLUMNS)?, m.ptr(page + COLUMNS + 8)?, 0x50, 96)? };
    Ok((1..=512).contains(&columns).then_some(Query::Ledger { table, columns: columns as u16 }))
}

fn search(p: &mut Pass, root: usize, show: bool) -> Result<Option<LedgerSearch>> {
    let w = p.widgets();
    let mut edit = w.call(root, GuiWindow::FIND_EDIT_BOX, &[root, c"ledger_text_filter".as_ptr() as usize])?;
    if edit == 0 {
        edit = w.call(root, GuiWindow::FIND_EDIT_BOX, &[root, c"search_editbox".as_ptr() as usize])?;
    }
    for name in [c"filter_edit_box_bg", c"filter_edit_box_icon"] {
        p.image(IconNode::new(name, TipSpec::Empty).show(Element(show)))?;
    }
    if edit == 0 {
        return Ok(None);
    }
    w.visible(edit, show)?;
    if !show {
        return Ok(None);
    }
    let editor = edit + GuiEditBox::EDITOR;
    let text = w.call(editor, EDIT_TEXT, &[editor])?;
    Ok(crate::host().ledger_search(game_string::read(w.m, text)?, lang::player() == lang::Language::SimpChinese))
}
const FILTER_TIPS: [&CStr; 7] = [
    c"FILTER_ALLIES_DESC",
    c"FILTER_RIVALS_DESC",
    c"FILTER_WAR_ENEMIES_DESC",
    c"FILTER_WAR_ALLIES_DESC",
    c"FILTER_POS_OPINION_DESC",
    c"FILTER_NEG_OPINION_DESC",
    c"FILTER_PLAYERS_DESC",
];
fn filters(p: &mut Pass, h: &mut Host, show: bool, data: Option<&Snapshot>) -> Result<()> {
    p.list_visible(ListSpec::auto(b"filter_list"), show)?;
    if !show {
        return Ok(());
    }
    let Some(Snapshot::Ledger(page)) = data else { return Ok(()) };
    let labels = &page.filters;
    p.page_rows(b"filter_list", h.query, b"filter_list_item", 0..labels.len(), |p, i| {
        let mask = 1 << i;
        let tip = construction::localized_tip(p.memory(), FILTER_TIPS.get(i).copied(), true)?;
        p.field(LabelNode::new(c"label", Some(labels[i].as_bytes()), tip.as_ref()).row())?;
        let mut node = CheckboxNode::new(c"checkbox", h.groups & mask != 0, Click::Bound(Local::Filter(mask).into()), tip.as_ref());
        node.0.lookup = Lookup::Checkbox(h.groups & mask != 0);
        p.checkbox(node)?;
        Ok(())
    })
}
pub(super) fn initial_sort(query: Option<Query>) -> Sort {
    let column = match query {
        Some(Query::Ledger { table: Table::Countries | Table::Government, .. }) => Some(1),
        Some(Query::Ledger { table: Table::Scores | Table::AgeScores, .. }) => Some(0),
        _ => None,
    };
    Sort { by: column, descending: false }
}

pub(super) fn reuse_slots(query: Query, template: &[u8]) -> bool {
    template == b"default_listbox_entry" && initial_sort(Some(query)).by.is_some()
}

pub(super) fn order(data: &Ledger, groups: u16, mut search: Option<LedgerSearch>, sort: Sort) -> Vec<usize> {
    let keep = data
        .nations
        .iter()
        .map(|n| n.viewer || ((groups == 0 || groups & n.groups != 0) && search.as_mut().is_none_or(|s| s(n.name.as_bytes().to_vec()))))
        .collect::<Vec<_>>();
    let mut indices = data.lines.iter().enumerate().filter_map(|(i, l)| l.nation.is_none_or(|n| keep.get(n) == Some(&true)).then_some(i)).collect::<Vec<_>>();
    if let Some(column) = sort.by {
        indices.sort_by(|&a, &b| {
            let value = |i: usize| data.lines[i].cells.get(column).map(|c| (c.key(), c.text.as_bytes()));

            sort.compare(&a, &b, |_, &a, &b| value(a).cmp(&value(b)))
        })
    }
    indices
}
// Ledger widgets are named by column, and retained when their column
// disappears. Hide all descendants before revealing just this page's set.
fn reset_window(w: &WidgetPass, root: usize) -> Result<()> {
    let was_open = w.m.u8(root + GuiWindow::OPEN)? != 0;
    let gui = root + GuiWindow::GUI;
    w.set(gui, eu4_harmony_core_native::objects::gui::window_gui::HIDE, &[gui])?;
    // The list already laid out its rows. Another layout after filling the
    // cells would recursively hide the active columns outside the viewport.
    if was_open {
        w.show_root(root)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Column {
    x: i32,
    width: i32,
    margin: i32,
    height: i32,
    baseline: i32,
}

impl Column {
    fn center(self, w: &WidgetPass, at: usize, slot: usize) -> Result<i32> {
        let mut size = [0i32; 2];
        w.call(at, slot, &[at, size.as_mut_ptr() as usize])?;
        Ok((self.height - size[1]) / 2 + self.baseline)
    }
    fn label_x(self, kind: u32) -> i32 {
        self.x - if matches!(kind, 7 | 9..=15 | 17..=19) { self.margin } else { 0 }
    }
    fn button_x(self, kind: u32, width: i32) -> i32 {
        match kind {
            6 => self.x + (self.width - width) / 2 - self.margin,
            7 | 9..=15 | 17..=19 => self.label_x(kind) + self.width - width,
            _ => self.x,
        }
    }
}

fn label(p: &mut Pass, i: usize, col: Column, kind: u32, header: bool, text: &[u8]) -> Result<usize> {
    let root = p.window().addr();
    let w = p.widgets();
    let at = LABEL.call(w.m, [i, root, if header { c"ledger_default_button_text".as_ptr() as usize } else { 0 }])?;
    w.check()?;
    if at != 0 {
        let align: u32 = match kind {
            6 => 2,
            7 | 9..=15 | 17..=19 => 1,
            _ => 0,
        };
        LABEL_WIDTH.target().call(w.m, [at, col.width as usize])?;
        w.check()?;
        let renderer = w.m.ptr(at + GuiTextBox::RENDERER)?;
        w.m.write(at + TEXT_ALIGN, &align.to_ne_bytes())?;
        w.m.write(renderer + RENDER_ALIGN, &align.to_ne_bytes())?;

        p.field_at(Label(at), LabelNode::new(c"ledger_default_textbox", Some(text), TipSpec::Empty))?;
        w.visible(at, true)?;
        let y = if header { 10 } else { col.center(w, at, chart::LABEL_SIZE)? };
        let pos = eu4_harmony_core_domain::input::GuiPos::new(col.label_x(kind) + i32::from(header), y);
        w.set(at, LABEL_POS, &[at, std::ptr::from_ref(&pos) as usize])?;
    }
    Ok(at)
}
fn ledger_text(bytes: Vec<u8>) -> Result<GameText> {
    GameText::from_vec(bytes).map_err(|_| "ledger tooltip too long".into())
}

fn header_tip(m: &Memory, col: usize, main: Vec<u8>) -> Result<HoverContent> {
    let mut key = game_string::read(m, col)?;
    key.extend_from_slice(b"_DELAYED");
    let key = CString::new(key).map_err(|_| "ledger column localisation key")?;
    let mut delayed = game_string::localized(m, key.as_ptr() as usize)?;
    if delayed == key.as_bytes() {
        delayed.clear();
    }
    if !delayed.is_empty() {
        delayed.push(b'\n');
    }
    delayed.extend(game_string::localized(m, c"LEDGER_SORT_DELAYED".as_ptr() as usize)?);
    Ok(HoverContent::new(ledger_text(main)?, ledger_text(delayed)?))
}

fn headers(p: &mut Pass, header: usize, width: i32, page: usize, n: usize, last: &[Cell], height: i32) -> Result<Vec<Column>> {
    let w = p.widgets();
    let m = w.m;
    if header != 0 {
        reset_window(w, header)?;
    }
    let start = m.ptr(page + COLUMNS)?;

    let columns = (0..n).map(|i| start + i * 0x50).collect::<Vec<_>>();
    let mut remaining = width;
    let mut weight = 0;
    for &col in &columns {
        remaining -= m.i32(col + 0x44)?.max(0);
        weight += m.i32(col + 0x40)?.max(0);
    }
    let baseline = m.i32(m.at(BASELINE))?;
    let margin = m.i32(m.at(RIGHT_MARGIN))?;
    let unit = remaining.max(0) / weight.max(1);
    let mut x = 0;
    let mut result = Vec::new();
    for (i, col) in columns.into_iter().enumerate() {
        let fixed = m.i32(col + 0x44)?;
        let width = if fixed > 0 { fixed } else { unit * m.i32(col + 0x40)?.max(0) };
        let geometry = Column { x, width, margin, height, baseline };
        let kind = last.get(i).map_or(0, |c| c.kind);
        result.push(geometry);
        if header != 0 {
            let at = HEADER.call(m, [i, col + 0x20, m.u32(col + 0x48)? as usize, header, 0])?;
            w.check()?;
            if at != 0 {
                let mut size = [0i32; 2];
                w.call(at, panels::widgets::ICON_SIZE, &[at, size.as_mut_ptr() as usize])?;
                w.set(at, HEADER_POS, &[at, geometry.button_x(kind, size[0]) as u32 as usize])?;

                p.button_at(Button(at), ButtonNode::local(c"ledger_default_button", Local::Sort(i), TipSpec::Empty).show(Element(true)), |_, _| Ok(()))?;
            }
            let main = title(m, col)?;

            let field = label(&mut p.at_window(GuiWindow::from_addr(header).unwrap()), i, geometry, kind, true, &main)?;
            let tip = header_tip(m, col, main)?;
            if at != 0 && game_string::read(m, col + 0x20)? == b"ledger_default_button" {
                p.element_tip(DisplayedObjectId::from_addr(at), tip.clone());
            }
            if field != 0 {
                p.element_tip(DisplayedObjectId::from_addr(field), tip);
            }
        }
        x += width;
    }
    Ok(result)
}
fn texture(w: &WidgetPass, icon: usize, path: &[u8]) -> Result<()> {
    if path.is_empty() {
        return game_string::with_string(w.m, b"GFX_idea_unknown", |s| w.set(icon, PROJECT_SPRITE, &[icon, s]));
    }
    let scene = GuiManager::current(w.m)?.ok_or("missing ledger manager")?.scene(w.m)?.ok_or("missing ledger scene")?.addr();
    let viewport = w.m.u64(scene + VIEW_SIZE)?;
    let size = (viewport & 0xffff) | ((viewport >> 16) & 0xffff0000);
    let fallback = game_string::with_string(w.m, b"GFX_idea_unknown", |s| FALLBACK.target().call(w.m, [scene, s]))?;
    game_string::with_string(w.m, path, |s| {
        w.check()?;
        let address = game_heap::new(w.m, IMAGE_SIZE)?;
        let image = match IMAGE.target().call(w.m, [address, size as usize, s, fallback, scene]) {
            Ok(image) => image,
            Err(error) => {
                game_heap::delete(w.m, address, IMAGE_SIZE)?;
                return Err(error);
            }
        };
        w.set(icon, LEDGER_IMAGE, &[icon, image])?;
        w.set(icon, REFIT, &[icon])
    })
}
fn place(w: &WidgetPass, at: usize, col: Column) -> Result<()> {
    let y = col.center(w, at, panels::widgets::ICON_SIZE)?;
    let pos = col.x as u32 as usize | ((y as u32 as usize) << 32);
    w.set(at, HEADER_POS, &[at, pos])?;
    w.visible(at, true)
}

fn render(p: &mut Pass, j: usize, col: Column, c: &Cell) -> Result<()> {
    let row = p.window().addr();
    let idler = p.idler().addr();
    let x = col.x;
    let w = p.widgets();
    let at = match c.kind {
        23 => {
            let at = chart::ICON.target().call(w.m, [j, row, c"ledger_shield".as_ptr() as usize, b'i' as usize])?;
            w.check()?;
            if at != 0 {
                if let Some(&tag) = c.flags.first() {
                    w.icon_shield(idler, Icon(at), tag)?;
                    place(w, at, col)?;
                } else {
                    w.visible(at, false)?;
                }
            }
            at
        }
        3 | 4 => {
            // Titles and belligerents use nested shield buttons, unlike
            // the single country icon. The list owns the nested windows.
            if c.flags.is_empty() {
                return Ok(());
            }
            let at = SHIELDS.target().call(w.m, [j, row])?;
            w.check()?;
            if at == 0 {
                return Ok(());
            }
            let template: &[u8] = if c.kind == 3 { b"ledger_title_entry" } else { b"ledger_war_entry" };

            return p.group_at(at, c.flags.iter().enumerate().map(|(i, t)| RowSpec::new(i, template).slot(t.0)), |p, i| {
                if i == 0 {
                    let first = p.window().addr();
                    let mut size = [0i32; 2];
                    w.call(first, GuiWindow::GET_SIZE, &[first, size.as_mut_ptr() as usize])?;
                    let dimensions = col.width as u32 as u64 | ((size[1] as u32 as u64) << 32);
                    w.m.write(at + SHIELDS_SIZE, &dimensions.to_ne_bytes())?;
                    let y = (col.height - size[1]) / 2 + col.baseline;
                    w.set(at, SHIELDS_POS, &[at, x as u32 as usize | ((y as u32 as usize) << 32)])?;
                }

                let mut node = ButtonNode::new(c"shield", Click::Inactive, (&c.help, &c.delayed));
                node.keep_receiver = true;
                node.shield = Some((c.flags[i], true));
                p.paint_button(node, |w, b| w.set(b.0, eu4_harmony_core_native::objects::GuiButton::SET_LEFT_CLICK, &[b.0, 0])).map(drop)
            });
        }
        21 | 22 | 25 => {
            let (template, key) = match c.kind {
                21 => (c"ledger_religion_icon", b'r'),
                22 => (c"ledger_trade_icon", b'u'),
                _ => (c"ledger_half_size_icon_0", b's'),
            };
            let at = chart::ICON.target().call(w.m, [j, row, template.as_ptr() as usize, key as usize])?;
            w.check()?;
            if at != 0 {
                let node = IconNode::new(template, TipSpec::Empty).frame((c.kind != 25).then_some(c.number));
                p.image_at(Icon(at), node, |w, icon| {
                    if c.kind == 25 {
                        texture(w, icon.0, c.image.as_bytes())?;
                    }
                    Ok(())
                })?;
                place(w, at, col)?;
            }
            at
        }
        24 if !c.text.is_empty() => {
            let at = game_string::with_string(w.m, c.text.as_bytes(), |s| HEADER.call(w.m, [j, s, c.frame as usize, row, 0]))?;
            w.check()?;
            if at != 0 {
                w.set(at, LEDGER_STATE, &[at, c.state as usize])?;
                w.set(at, eu4_harmony_core_native::objects::GuiButton::SET_LEFT_CLICK, &[at, 0])?;

                p.button_at(Button(at), ButtonNode::new(c"ledger_default_button", Click::Decorative { enabled: c.enabled }, TipSpec::Empty), |_, _| Ok(()))?;
                place(w, at, col)?;
            }
            at
        }
        26 => {
            let at = chart::ENTRY.target().call(w.m, [j, row, c"ledger_great_project_entry".as_ptr() as usize])?;
            w.check()?;
            if at != 0 {
                w.set(at, 0x38, &[at, x as u32 as usize])?;
                w.window(at, true)?;

                let mut project = p.at_window(GuiWindow::from_addr(at).unwrap());
                project.text(c"ledger_great_project_name_label", c.text.as_bytes())?;
                project.paint(IconNode::new(c"ledger_great_project_icon", (&c.help, &c.delayed)), |w, icon| {
                    game_string::with_string(w.m, c.image.as_bytes(), |s| w.set(icon.0, PROJECT_SPRITE, &[icon.0, s]))
                })?;
            }
            at
        }

        _ => label(p, j, col, c.kind, false, c.text.as_bytes())?,
    };
    p.element_tip(DisplayedObjectId::from_addr(at), (&c.help, &c.delayed));
    Ok(())
}
// Recreate a row when its widget types or the number of shields change.
pub(super) fn row_key(index: usize, cells: &[Cell]) -> usize {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut shape = DefaultHasher::new();
    for c in cells {
        c.kind.hash(&mut shape);
        c.flags.len().hash(&mut shape);
        if c.kind == 24 {
            c.text.as_bytes().hash(&mut shape);
        }
    }
    (shape.finish() as usize) << 32 | index
}
pub(super) fn project(p: &mut Pass, h: &mut Host, data: Option<&Snapshot>) -> Result<()> {
    let w = p.widgets();
    let root = h.root.addr();
    let page = current(w.m, h)?;
    let index_page = w.m.u32(page + 0xa8)? == 0;
    let filtered = h.query.is_some() && w.m.u8(page + 0xac)? != 0;
    filters(p, h, filtered, data)?;
    let text = search(p, root, filtered)?;

    let list = b"default_listbox";
    let graph = matches!(h.query,Some(Query::Ledger{table,..}) if table.graph());
    let pie = matches!(h.query, Some(Query::Ledger { table: Table::Pie, .. }));
    let ready = matches!(data, Some(Snapshot::Ledger(_)));
    let graph = graph && ready;
    let pie = pie && ready;
    let shown = h.query.is_some() && ready && !graph && !pie;

    p.image(
        IconNode::new(c"ledger_great_projects_bg", TipSpec::Empty)
            .show(Element(index_page || shown && matches!(h.query, Some(Query::Ledger { table: Table::Projects, .. })))),
    )?;
    let lines = p.panel(b"ledger_linegraphs", graph)?;
    let legend = p.panel(b"ledger_linegraph_legend", graph)?;
    let pies = p.panel(b"ledger_piecharts", pie)?;
    p.image(IconNode::new(c"ledger_linegraph_bg", TipSpec::Empty).show(Element(index_page || graph)))?;
    let header = p.panel(b"ledger_sort_buttons", shown)?.map_or(0, |v| v.addr());
    p.list_visible(ListSpec::auto(list), shown)?;
    let (Some(Query::Ledger { table, columns }), Some(Snapshot::Ledger(data))) = (h.query, data) else {
        // A pending demand must not destroy the preceding page's row slots.
        return Ok(());
    };
    if table != data.table {
        return Err("ledger page definition changed".into());
    }
    let indices = order(data, if filtered { h.groups } else { 0 }, text, h.sort);
    if graph {
        return chart::show(p, h, lines, legend, data, &indices);
    }
    if pie {
        return chart::pies(p, h, pies, data);
    }
    let template = b"default_listbox_entry";
    let reuse = h.query.is_some_and(|q| reuse_slots(q, template));

    let ledger_root = p.window();
    let measure = |scope: &mut Pass| {
        scope.at_window(ledger_root).list_width(ListSpec::auto(list), |list| {
            let mut size = [0i32; 2];
            WIDTH.target().call(w.m, [list.addr(), size.as_mut_ptr() as usize])?;
            w.check()?;
            Ok(size[0])
        })
    };
    let keys = indices.iter().enumerate().map(|(slot, &i)| if reuse { slot } else { row_key(i, &data.lines[i].cells) });
    // Native measurement uses the first row, including on the first page.
    let last = indices.last().map_or(&[][..], |&i| data.lines[i].cells.as_ref());

    let mut positions = Vec::new();
    let mut roots = std::collections::BTreeSet::new();
    p.page_rows(list, h.query, template, keys, |p, slot| {
        let row = p.window().addr();
        roots.insert(row);
        if slot == 0 {
            if let Some(width) = measure(p)? {
                let mut size = [0i32; 2];
                w.call(row, GuiWindow::GET_SIZE, &[row, size.as_mut_ptr() as usize])?;
                positions = headers(p, header, width, page, columns as usize, last, size[1])?;
            }
        }
        let i = indices[slot];
        reset_window(w, row)?;
        let line = &data.lines[i];
        for (j, (c, &col)) in line.cells.iter().zip(&positions).enumerate() {
            render(p, j, col, c)?;
            if c.kind == 23 && c.flags.first() == Some(&p.actor()) {
                let at = if let Some(&old) = h.highlights.get(&(table, row)) {
                    old
                } else {
                    let name = c"ledger_item_background".as_ptr() as usize;
                    let at = BACKGROUND.target().call(w.m, [row, name, name, 0])?;
                    w.check()?;
                    w.set(at, SEND_BACK, &[at])?;
                    at
                };
                w.visible(at, true)?;
                h.highlights.insert((table, row), at);
            }
        }

        Ok(())
    })?;
    if indices.is_empty() {
        if let Some(mut width) = measure(p)? {
            if width == 0 && w.m.base != 0 {
                // An empty standard list has no first row to measure.
                let temp = panels::lists::create(w, p.manager().addr(), template)?;
                let mut size = [0i32; 2];
                let root = temp.root.addr();
                let measured = w.call(root, GuiWindow::GET_SIZE, &[root, size.as_mut_ptr() as usize]);
                panels::lists::destroy(w.m, temp.entry.addr());
                measured?;
                width = size[0];
            }
            headers(p, header, width, page, columns as usize, last, 0)?;
        }
    }
    h.highlights.retain(|&(_, root), _| roots.contains(&root));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reused_rows_keep_the_viewport_and_only_the_current_columns() {
        use eu4_harmony_core_native::{
            objects::{gui::window_gui, GuiElement},
            test_image::Object,
        };
        const CURRENT: usize = 0x100;
        const STALE: usize = 0x110;
        const VISIBLE: usize = 8;
        extern "C" fn hide(gui: usize) -> usize {
            let row = gui - GuiWindow::GUI;
            for offset in [GuiWindow::OPEN, CURRENT + VISIBLE, STALE + VISIBLE] {
                unsafe { *((row + offset) as *mut u8) = 0 };
            }
            0
        }
        extern "C" fn open(row: usize) -> usize {
            unsafe { *((row + GuiWindow::OPEN) as *mut u8) = 1 };
            0
        }
        extern "C" fn show(cell: usize) -> usize {
            unsafe { *((cell + VISIBLE) as *mut u8) = 1 };
            0
        }
        let m = Memory { base: 0 };
        let w = WidgetPass::new(&m, &|| true);
        for in_view in [0, 1] {
            let row = Object::new(0x120)
                .points_to(0, Object::new(0x50).u64(GuiWindow::SHOW_ROOT, open as *const () as u64))
                .points_to(GuiWindow::GUI, Object::new(0x98).u64(window_gui::HIDE, hide as *const () as u64))
                .points_to(CURRENT, Object::new(0x90).u64(GuiElement::SHOW, show as *const () as u64))
                .u8(GuiWindow::OPEN, in_view)
                .u8(STALE + VISIBLE, 1);
            reset_window(&w, row.at()).unwrap();
            w.visible(row.at() + CURRENT, true).unwrap();
            assert_eq!(m.u8(row.at() + GuiWindow::OPEN), Ok(in_view));
            assert_eq!(m.u8(row.at() + CURRENT + VISIBLE), Ok(1));
            assert_eq!(m.u8(row.at() + STALE + VISIBLE), Ok(0));
        }
    }
}
