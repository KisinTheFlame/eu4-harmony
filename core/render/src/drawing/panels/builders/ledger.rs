use super::*;
use eu4_harmony_core_native::game_heap;
use panels::widgets::{FrameTarget, Icon};
const PROJECT_SPRITE: usize = 0x2b0;
const LEDGER_IMAGE: usize = 0x2a8;
const REFIT: usize = 0x300;
const LEDGER_STATE: usize = 0x1b0;
const VIEW_SIZE: usize = 0x488;
use crate::drawing::panels::widgets::IMAGE_SIZE;
static FALLBACK: CheckedCall<2> = CheckedCall::direct(0x8efe86, "e8 f5 f6 be 00", "Leader modifier fallback");
static IMAGE: CheckedCall<5> = CheckedCall::direct(0x8efeb0, "e8 8b 89 c6 00", "Leader modifier graphic");
use eu4_harmony_core_base::lang;
use eu4_harmony_core_native::{containers, objects::GuiEditBox, points::GameFunction};
use eu4_harmony_core_text::unicode::LedgerSearch;
use eu4_harmony_core_world::domain::{
    builders::{Cell, Ledger},
    CheckedCall,
};
const INDEX: usize = 0x48;
pub(super) const DIRTY: usize = 0x4c;
const BOOKMARKS: usize = 0x68;
const BOOKMARK_STRIDE: usize = 0x30;
const PAGES: usize = 0x50;
const STRIDE: usize = 0xb0;
const COLUMNS: usize = 0x50;
pub(super) const EDIT_TEXT: usize = 0x98;
pub(super) use panels::widgets::LABEL_POS;
const HEADER_POS: usize = 0x288;
pub(super) const LABEL: GameFunction<3> = GameFunction::at(0x117b080);
const HEADER: GameFunction<5> = GameFunction::at(0x117b430);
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
pub(super) fn query(p: &mut Pass, h: &Host) -> Result<Option<Query>> {
    let m = p.w.m;
    let root = h.root.addr();
    let page = current(m, h)?;
    let index = m.u32(h.owner + INDEX)? as usize;
    let count = containers::span(m.ptr(h.owner + PAGES)?, m.ptr(h.owner + PAGES + 8)?, STRIDE, 128)?;
    p.local(root, c"close", Local::Close)?;
    for (button, to) in [(c"prev", adjacent(index, count, false)), (c"next", adjacent(index, count, true)), (c"index", 0)] {
        p.local(root, button, Local::Page(index, to))?;
    }
    let bookmarks = m.ptr(h.owner + BOOKMARKS)?;
    let length = containers::span(bookmarks, m.ptr(h.owner + BOOKMARKS + 8)?, BOOKMARK_STRIDE, 128)?;
    for (idx, name) in [c"bookmark_0", c"bookmark_1", c"bookmark_2", c"bookmark_3", c"bookmark_4"].into_iter().enumerate() {
        if let Some(b) = p.w.button(root, name)? {
            if idx < length {
                let main = title(m, bookmarks + idx * BOOKMARK_STRIDE + 8)?;
                p.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(ledger_text(main)?, GameText::empty()));
            }
            let to = m.u32(b.0 + 0x10)? as usize;
            if to < count {
                p.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Local(Local::Page(index, to)));
            }
        }
    }
    let layout = m.u32(page + 0xa8)?;
    p.child(root, b"ledger_index", layout == 0)?;
    p.label(root, c"page_number", m.u32(h.owner + INDEX)?.to_string())?;
    p.label(root, c"ledger_header", title(m, page + 0x30)?)?;
    let rows = if layout == 3 { 0 } else { m.ptr(page + 0x18)?.wrapping_sub(m.base) };
    let Some(table) = Table::identify(rows, m.ptr(page + 8)?.wrapping_sub(m.base)) else { return Ok(None) };
    if table == Table::Pie {
        let count = containers::span(m.ptr(page + 0x68)?, m.ptr(page + 0x70)?, 0x40, 16)?;
        return Ok((count == 4).then_some(Query::Ledger { table, columns: 4 }));
    }
    let columns = if table.graph() { m.u32(page + 0x88)? as usize } else { containers::span(m.ptr(page + COLUMNS)?, m.ptr(page + COLUMNS + 8)?, 0x50, 96)? };
    Ok((1..=512).contains(&columns).then_some(Query::Ledger { table, columns: columns as u16 }))
}
fn search(w: &WidgetPass, root: usize, show: bool) -> Result<Option<LedgerSearch>> {
    let mut edit = w.call(root, GuiWindow::FIND_EDIT_BOX, &[root, c"ledger_text_filter".as_ptr() as usize])?;
    if edit == 0 {
        edit = w.call(root, GuiWindow::FIND_EDIT_BOX, &[root, c"search_editbox".as_ptr() as usize])?;
    }
    for name in [c"filter_edit_box_bg", c"filter_edit_box_icon"] {
        if let Some(icon) = w.icon(root, name)? {
            w.visible(icon.0, show)?
        }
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
    Ok(LedgerSearch::new(game_string::read(w.m, text)?, lang::player() == lang::Language::SimpChinese))
}
fn filters(p: &mut Pass, h: &mut Host, show: bool) -> Result<()> {
    let list = p.w.listbox(h.root.addr(), b"filter_list")?;
    if list == 0 {
        return Ok(());
    }
    p.w.visible(list + GuiListBox::ELEMENT, show)?;
    if !show {
        return Ok(());
    }
    let labels = [
        c"FILTER_ALLIES",
        c"FILTER_RIVALS",
        c"FILTER_WAR_ENEMIES",
        c"FILTER_WAR_ALLIES",
        c"FILTER_POS_OPINION",
        c"FILTER_NEG_OPINION",
        c"MSG_FILTER_NEIGHBOURS",
        c"MSG_FILTER_ENEMIES",
        c"ALL_KNOWN_COUNTRY_STARTS",
    ];
    let live = h.rows(p.w, list, b"filter_list_item", 0..labels.len())?;
    for (i, root) in live.into_iter().enumerate() {
        let mask = 1 << i;
        p.label(root, c"label", game_string::localized(p.w.m, labels[i].as_ptr() as usize)?)?;
        if let Some(b) = p.local(root, c"checkbox", Local::Filter(mask))? {
            p.w.button_frame(b, 1 + i32::from(h.groups & mask != 0))?
        }
    }
    Ok(())
}
pub(super) fn order(data: &Ledger, groups: u16, mut search: Option<LedgerSearch>, sort: Sort) -> Vec<usize> {
    let keep = data
        .nations
        .iter()
        .map(|n| n.viewer || ((groups == 0 || groups & n.groups != 0) && search.as_mut().is_none_or(|s| s.matches(n.name.as_bytes().to_vec()))))
        .collect::<Vec<_>>();
    let mut indices = data.lines.iter().enumerate().filter_map(|(i, l)| l.nation.is_none_or(|n| keep.get(n) == Some(&true)).then_some(i)).collect::<Vec<_>>();
    if let Some(column) = sort.column {
        indices.sort_by(|&a, &b| {
            let value = |i: usize| data.lines[i].cells.get(column).map(|c| (c.key(), c.text.as_bytes()));
            sort.compare(value(a).cmp(&value(b)))
        })
    }
    indices
}
fn display(c: &Cell) -> Vec<u8> {
    if !c.text.is_empty() {
        return c.text.as_bytes().to_vec();
    }
    match c.kind {
        17..=19 => c.number.to_string().into_bytes(),
        _ => Vec::new(),
    }
}
fn label(w: &WidgetPass, root: usize, i: usize, x: i32, header: bool, text: &[u8]) -> Result<usize> {
    let at = LABEL.call(w.m, [i, root, if header { c"ledger_default_button_text".as_ptr() as usize } else { 0 }])?;
    w.check()?;
    if at != 0 {
        let pos = crate::input::GuiPos::new(x, if header { 10 } else { 0 });
        w.set(at, LABEL_POS, &[at, std::ptr::from_ref(&pos) as usize])?;
        w.text(Label(at), text)?;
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

fn headers(p: &mut Pass, previous: &mut Vec<usize>, header: usize, list: usize, page: usize, n: usize) -> Result<Vec<i32>> {
    let w = p.w;
    let m = w.m;
    for old in previous.drain(..) {
        w.visible(old, false)?;
    }
    let start = m.ptr(page + COLUMNS)?;
    let mut size = [0i32; 2];
    WIDTH.target().call(m, [list, size.as_mut_ptr() as usize])?;
    w.check()?;
    let columns = (0..n).map(|i| start + i * 0x50).collect::<Vec<_>>();
    let mut remaining = size[0];
    let mut weight = 0;
    for &col in &columns {
        remaining -= m.i32(col + 0x44)?.max(0);
        weight += m.i32(col + 0x40)?.max(0);
    }
    let mut x = 0;
    let mut result = Vec::new();
    for (i, col) in columns.into_iter().enumerate() {
        result.push(x);
        if header != 0 {
            let at = HEADER.call(m, [i, col + 0x20, m.u32(col + 0x48)? as usize, header, 0])?;
            w.check()?;
            if at != 0 {
                w.set(at, HEADER_POS, &[at, x as u32 as usize])?;
                previous.push(at);
                w.enabled(Button(at), true)?;
                p.wanted.insert(DisplayedObjectId::from_addr(at), Intent::Local(Local::Sort(i)));
            }
            let main = title(m, col)?;
            let field = label(w, header, i, x + 1, true, &main)?;
            let tip = header_tip(m, col, main)?;
            if at != 0 && game_string::read(m, col + 0x20)? == b"ledger_default_button" {
                p.tips.insert(DisplayedObjectId::from_addr(at), tip.clone());
            }
            if field != 0 {
                p.tips.insert(DisplayedObjectId::from_addr(field), tip);
                previous.push(field);
            }
        }
        x += m.i32(col + 0x44)?.max(0) + remaining.max(0) * m.i32(col + 0x40)?.max(0) / weight.max(1);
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
fn place(w: &WidgetPass, at: usize, x: i32) -> Result<()> {
    let pos = x as u32 as usize | ((-5i32 as u32 as usize) << 32);
    w.set(at, HEADER_POS, &[at, pos])?;
    w.visible(at, true)
}
fn tip(p: &mut Pass, at: usize, c: &Cell) {
    if at != 0 && (!c.help.is_empty() || !c.delayed.is_empty()) {
        p.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(c.help.clone(), c.delayed.clone()));
    }
}
fn render(p: &mut Pass, idler: usize, row: usize, j: usize, x: i32, c: &Cell) -> Result<()> {
    let w = p.w;
    let at = match c.kind {
        3 | 4 | 23 => {
            for (i, &tag) in c.flags.iter().enumerate() {
                let at = game_string::with_string(w.m, b"ledger_default_shield", |s| HEADER.call(w.m, [j + 128 * i, s, 1, row, 0]))?;
                w.check()?;
                if at != 0 {
                    w.country_shield(idler, Button(at), tag, true)?;
                    place(w, at, x + 22 * i as i32)?;
                    tip(p, at, c);
                }
            }
            return Ok(());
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
                if c.kind == 25 {
                    texture(w, at, c.image.as_bytes())?;
                } else {
                    w.frame(FrameTarget::Icon(Icon(at)), c.number)?;
                }
                place(w, at, x)?;
            }
            at
        }
        24 if !c.text.is_empty() => {
            let at = game_string::with_string(w.m, c.text.as_bytes(), |s| HEADER.call(w.m, [j, s, c.frame as usize, row, 0]))?;
            w.check()?;
            if at != 0 {
                w.set(at, LEDGER_STATE, &[at, c.state as usize])?;
                w.enabled(Button(at), c.enabled)?;
                place(w, at, x)?;
            }
            at
        }
        26 => {
            let at = chart::ENTRY.target().call(w.m, [j, row, c"ledger_great_project_entry".as_ptr() as usize])?;
            w.check()?;
            if at != 0 {
                w.set(at, 0x38, &[at, x as u32 as usize])?;
                w.window(at, true)?;
                p.label(at, c"ledger_great_project_name_label", c.text.as_bytes())?;
                if let Some(icon) = w.icon(at, c"ledger_great_project_icon")? {
                    game_string::with_string(w.m, c.image.as_bytes(), |s| w.set(icon.0, PROJECT_SPRITE, &[icon.0, s]))?;
                    tip(p, icon.0, c);
                }
            }
            at
        }
        _ => label(w, row, j, x, false, &display(c))?,
    };
    tip(p, at, c);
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
pub(super) fn project(p: &mut Pass, idler: usize, h: &mut Host, data: Option<&Snapshot>) -> Result<()> {
    let w = p.w;
    let root = h.root.addr();
    let page = current(w.m, h)?;
    let filtered = h.query.is_some() && w.m.u8(page + 0xac)? != 0;
    filters(p, h, filtered)?;
    let text = search(w, root, filtered)?;
    let list = w.listbox(root, b"default_listbox")?;
    let graph = matches!(h.query,Some(Query::Ledger{table,..}) if table.graph());
    let pie = matches!(h.query, Some(Query::Ledger { table: Table::Pie, .. }));
    let ready = matches!(data, Some(Snapshot::Ledger(_)));
    let graph = graph && ready;
    let pie = pie && ready;
    let shown = h.query.is_some() && ready && !graph && !pie;
    if let Some(bg) = w.icon(root, c"ledger_great_projects_bg")? {
        w.visible(bg.0, shown && matches!(h.query, Some(Query::Ledger { table: Table::Projects, .. })))?;
    }
    let lines = p.child(root, b"ledger_linegraphs", graph)?;
    let legend = p.child(root, b"ledger_linegraph_legend", graph)?;
    let pies = p.child(root, b"ledger_piecharts", pie)?;
    if let Some(bg) = w.icon(root, c"ledger_linegraph_bg")? {
        w.visible(bg.0, graph)?
    }
    let header = p.child(root, b"ledger_sort_buttons", shown)?;
    if list == 0 {
        return Ok(());
    }
    w.visible(list + GuiListBox::ELEMENT, shown)?;
    let (Some(Query::Ledger { table, columns }), Some(Snapshot::Ledger(data))) = (h.query, data) else {
        if let Some(rows) = h.lists.get_mut(&list) {
            rows.retire(w.m)?
        }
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
    let positions = headers(p, &mut h.headers, header, list, page, columns as usize)?;
    let live = h.rows(w, list, b"default_listbox_entry", indices.iter().map(|&i| row_key(i, &data.lines[i].cells)))?;
    for (row, i) in live.into_iter().zip(indices) {
        let line = &data.lines[i];
        for (j, (c, &x)) in line.cells.iter().zip(&positions).enumerate() {
            render(p, idler, row, j, x, c)?;
        }
    }
    Ok(())
}
