//! The graph owns its icons. Only the selected series send sample vectors.
use super::*;
use eu4_harmony_core_domain::builders::{Cell, Ledger};
use eu4_harmony_core_native::{objects::GuiTextBox, points::CheckedCall};
pub(super) static ICON: CheckedCall<4> = CheckedCall::direct(0x1191bb4, "e8 07 96 fe ff", "Find ledger graph by index");
static SAMPLES: CheckedCall<2> = CheckedCall::direct(0x1191e97, "e8 94 b9 3f 00", "Copy ledger graph samples");
const COLOR_METHODS: usize = 0x119197b;
const COLOR_SLOT: usize = 0xf0;
const LEGEND_DEFAULT: usize = 0x1de;
use panels::widgets::ICON_SIZE as GRAPH_SIZE;
const GRAPH_ORIGIN: usize = 0x98;
pub(super) const LABEL_SIZE: usize = 0x270;
const GET_CHART: usize = 0x360;
const CHART_EXTENTS: usize = 0x180;
const CHART_RESIZE: usize = 0x1d0;
const CHART_RANGE: usize = 0x1f0;
const CHART_SIZE: usize = 0x158;
const PLACE: usize = 0x38;
const PIE_COLS_ONE: usize = 0x1d65250;
const LIST_BOX_WIDTH: usize = 0x1c0;
const LIST_SET_POS: usize = 0x90;
const LIST_SHOW: usize = 0xa0;
const LIST_REFRESH: usize = 0xd8;
pub(super) static ENTRY: CheckedCall<3> = CheckedCall::direct(0x11923d0, "e8 6b 94 fe ff", "Ledger pie entry");
static CENTER_PIE_ICON: CheckedCall<2> = CheckedCall::direct(0x1192571, "e8 9a 37 3f 00", "Center ledger pie icon");
static RESIZE_LIST_BOX: CheckedCall<2> = CheckedCall::direct(0x119288f, "e8 dc aa 55 ff", "Resize ledger pie legend list");
static PIE: CheckedCall<2> = CheckedCall::direct(0x1192da5, "e8 06 ba 3f 00", "Copy ledger pie weights and colors");
pub(super) fn points() -> Vec<Point> {
    vec![
        ICON.point(),
        Point::keep(0x1190939, "4c 8b 81 d0 02 00 00", "Ledger graph dimensions").uses(&[GRAPH_SIZE]),
        Point::keep(0x1190950, "4c 8b 81 98 00 00 00", "Ledger graph position").uses(&[GRAPH_ORIGIN]),
        Point::keep(0x1190ab1, "ff 90 70 02 00 00", "Ledger scale label dimensions").uses(&[LABEL_SIZE]),
        Point::keep(COLOR_METHODS, "48 8d 05 1e 73 ab 00", "Ledger color methods"),
        Point::keep(0x119196b, "4c 8b 81 f0 00 00 00", "Ledger legend color").uses(&[COLOR_SLOT]),
        Point::keep(0x11919ab, "c6 83 de 01 00 00 00", "Retain legend color").uses(&[LEGEND_DEFAULT]),
        Point::keep(0x1192303, "48 8d 15 46 2f bd 00 44 8b 44 82 fc", "Ledger pie column count table").uses(&[PIE_COLS_ONE]),
        ENTRY.point(),
        Point::keep(0x11924bb, "49 8b 9c 24 c0 01 00 00", "Ledger pie legend list width").uses(&[LIST_BOX_WIDTH]),
        Point::keep(0x119254b, "4c 8b 81 d0 01 00 00", "Resize ledger pie graphic").uses(&[CHART_RESIZE]),
        CENTER_PIE_ICON.point(),
        Point::keep(0x1192865, "ff 90 80 01 00 00", "Ledger pie graphic extents").uses(&[CHART_EXTENTS]),
        RESIZE_LIST_BOX.point(),
        Point::keep(0x1192897, "4c 8b b0 90 00 00 00", "Position ledger pie legend list").uses(&[LIST_SET_POS]),
        Point::keep(0x11928fc, "ff 90 a0 00 00 00", "Show ledger pie legend list").uses(&[LIST_SHOW]),
        PIE.point(),
        Point::keep(0x1192dd8, "ff 90 d8 00 00 00", "Refresh ledger pie legend list").uses(&[LIST_REFRESH]),
        Point::keep(0x1192396, "4c 8b 81 58 01 00 00", "Chart host dimensions").uses(&[CHART_SIZE]),
        Point::keep(0x1192512, "ff 50 38", "Position chart window").uses(&[PLACE]),
        Point::keep(0x119253e, "ff 92 60 03 00 00", "Ledger pie graphic").uses(&[GET_CHART]),
        SAMPLES.point(),
        Point::keep(0x1191bc2, "ff 92 60 03 00 00", "Ledger line chart").uses(&[GET_CHART]),
        Point::keep(0x1191e84, "f3 41 0f 11 be f0 01 00 00", "Common graph scale").uses(&[CHART_RANGE]),
        Point::keep(0x1191d5c, "0f 11 43 18 88 53 28 48 83 c3 30", "Ledger sample color and stride").uses(&[0x18, 0x30]),
    ]
}
#[derive(Default)]
pub(super) struct Chart {
    choices: BTreeMap<usize, (bool, u16)>,
    count: usize,
}
impl Chart {
    pub(super) fn clear(&mut self) {
        self.choices.clear()
    }
    pub(super) fn group(&mut self, mask: u16) {
        for (selected, groups) in self.choices.values_mut() {
            *selected = mask & *groups != 0;
        }
    }
    pub(super) fn toggle(&mut self, i: usize) {
        if let Some(v) = self.choices.get_mut(&i) {
            v.0 = !v.0
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Color {
    methods: usize,
    kind: u32,
    reserved: u32,
    rgba: [u32; 4],
    empty: u8,
    padding: [u8; 7],
}
impl Color {
    fn new(w: &WidgetPass, c: &Cell) -> Result<Self> {
        let end = w.m.at(COLOR_METHODS) + 7;
        let methods = end.wrapping_add_signed(w.m.i32(end - 4)? as isize);
        Ok(Self { methods, kind: c.color_type, reserved: 0, rgba: c.rgba, empty: u8::from(c.color_empty), padding: [0; 7] })
    }

    fn legend(self, p: &mut Pass) -> Result<()> {
        p.paint(IconNode::new(c"ledger_legend_plupp", TipSpec::Empty), |w, icon| {
            w.set(icon.0, COLOR_SLOT, &[icon.0, std::ptr::from_ref(&self) as usize])?;
            w.m.write(icon.0 + LEGEND_DEFAULT, &[0])?;

            Ok(())
        })
        .map(drop)
    }
}
#[repr(C)]
struct Sample {
    value: i32,
    reserved: u32,
    color: Color,
}
const _: () = assert!(size_of::<Sample>() == 0x30 && std::mem::offset_of!(Color, rgba) == 0x10);

fn pack_i32_pair(x: i32, y: i32) -> usize {
    (x as u32 as usize) | ((y as u32 as usize) << 32)
}

fn pie_grid_geometry(count: usize, cols: i32, parent_w: i32, entry_size: [i32; 2], legend_w: i32, index: usize) -> (i32, [i32; 2]) {
    let cols = cols.max(1);
    let div = ((count as i32) / cols).max(cols);
    let radius = ((parent_w / div) as f32 * 0.2) as i32;
    let row = (index as i32) / cols;
    let col = (index as i32) % cols;
    let span = radius as f32 * 2.5;
    let x = ((legend_w as f32 + span) * (col as f32) + (entry_size[0] + radius) as f32) as i32;
    let y = (entry_size[1] as f32 + (row as f32) * span) as i32;
    (radius, [x, y])
}

pub(super) fn pies(p: &mut Pass, h: &Host, parent: Option<GuiWindow>, data: &Ledger) -> Result<()> {
    let Some(parent) = parent.map(|v| v.addr()) else { return Ok(()) };
    let headers = [c"LEDGER_PIE_RELIGON", c"LEDGER_PIE_PRODUCTION", c"LEDGER_PIE_CULTURES", c"LEDGER_PIE_PROVINCES"];
    let count = data.lines.len().min(headers.len());
    if count == 0 {
        return Ok(());
    }
    p.at_window(GuiWindow::from_addr(parent).unwrap()).image(IconNode::new(c"ledger_piechart_bg", TipSpec::Empty).show(Element(true)))?;
    let w = p.widgets();
    let cols = if count <= 11 { w.m.i32(w.m.at(PIE_COLS_ONE) + (count - 1) * 4)? } else { 3 }.max(1);
    let mut size = [0i32; 2];
    w.call(parent, CHART_SIZE, &[parent, size.as_mut_ptr() as usize])?;
    let pair = |at, method| -> Result<[i32; 2]> {
        let mut out = [0i32; 2];
        let ptr = w.call(at, method, &[at, out.as_mut_ptr() as usize])?;
        if ptr != 0 && ptr != out.as_mut_ptr() as usize {
            Ok([w.m.i32(ptr)?, w.m.i32(ptr + 4)?])
        } else {
            Ok(out)
        }
    };
    for (i, (line, title)) in data.lines.iter().zip(headers).take(count).enumerate() {
        let root = ENTRY.target().call(w.m, [i, parent, c"ledger_piechart_entry".as_ptr() as usize])?;
        w.check()?;
        if root == 0 {
            continue;
        }
        let legend_list = w.listbox(root, b"legend_list")?;
        let legend_w = if legend_list != 0 { w.m.i32(legend_list + LIST_BOX_WIDTH)? } else { 0 };
        let entry_size = pair(root, CHART_SIZE)?;
        let (radius, [x, y]) = pie_grid_geometry(count, cols, size[0], entry_size, legend_w, i);
        w.set(root, PLACE, &[root, pack_i32_pair(x, y)])?;
        w.window(root, true)?;

        let mut p = p.at_window(GuiWindow::from_addr(root).unwrap());
        let mut pie_icon_and_chart = (0usize, 0usize);
        p.paint(IconNode::new(c"ledger_piechart", TipSpec::Empty).show(Element(true)), |w, icon| {
            let chart = w.call(icon.0, GET_CHART, &[icon.0])?;
            if chart == 0 {
                return Ok(());
            }
            w.set(chart, CHART_RESIZE, &[chart, pack_i32_pair(radius, radius)])?;
            CENTER_PIE_ICON.target().call(w.m, [icon.0, 0])?;
            w.check()?;
            let samples = line.cells.iter().map(|c| Ok(Sample { value: c.number, reserved: 0, color: Color::new(w, c)? })).collect::<Result<Vec<_>>>()?;
            let span = samples.as_ptr_range();
            let vector = [span.start, span.end, span.end];
            PIE.target().call(w.m, [chart, vector.as_ptr() as usize])?;
            w.check()?;
            pie_icon_and_chart = (icon.0, chart);
            Ok(())
        })?;

        p.text(c"ledger_piechart_header", game_string::localized(w.m, title.as_ptr() as usize)?)?;
        let (icon_addr, chart_addr) = pie_icon_and_chart;
        if icon_addr != 0 {
            let [icon_x, icon_y] = pair(icon_addr, GRAPH_ORIGIN)?;
            let header = w.find(root, GuiWindow::FIND_TEXT, c"ledger_piechart_header")?;
            if header != 0 {
                let [header_w, header_h] = pair(header, LABEL_SIZE)?;
                let pos = eu4_harmony_core_domain::input::GuiPos::new((icon_x as f32 - header_w as f32 * 0.5) as i32, icon_y - header_h);
                w.set(header, ledger::LABEL_POS, &[header, std::ptr::from_ref(&pos) as usize])?;
                ledger::LABEL_WIDTH.target().call(w.m, [header, header_w as usize])?;
                w.check()?;
                let renderer = w.m.ptr(header + GuiTextBox::RENDERER)?;
                w.m.write(header + ledger::TEXT_ALIGN, &2u32.to_ne_bytes())?;
                if renderer != 0 {
                    w.m.write(renderer + ledger::RENDER_ALIGN, &2u32.to_ne_bytes())?;
                }
            }
            if legend_list != 0 && chart_addr != 0 {
                let [rx, ry] = pair(chart_addr, CHART_EXTENTS)?;
                let list_h = (ry as f32 + ry as f32) as i32;
                RESIZE_LIST_BOX.target().call(w.m, [legend_list, pack_i32_pair(legend_w, list_h)])?;
                w.check()?;
                w.set(legend_list, LIST_SET_POS, &[legend_list, pack_i32_pair(icon_x + rx, icon_y)])?;
                w.set(legend_list, LIST_SHOW, &[legend_list])?;
            }
        }
        p.page_rows(b"legend_list", h.query, b"ledger_legend_piechart_entry", 0..line.cells.len(), |p, i| {
            let c = &line.cells[i];
            Color::new(w, c)?.legend(p)?;
            p.text(c"ledger_default_textbox", c.text.as_bytes())
        })?;
        if legend_list != 0 {
            w.set(legend_list, LIST_REFRESH, &[legend_list])?;
        }
    }
    Ok(())
}
fn scale(table: Table, max: i32, tick: i32) -> Vec<u8> {
    let value = i64::from(max) * i64::from(tick) / 5;
    match table {
        Table::IncomeGraph => [(value / 1000).to_string().as_bytes(), &[0xa4]].concat(),
        Table::InflationGraph => format!("{:.1}%", value as f64 / 10.).into_bytes(),
        Table::ScoreGraph => format!("{:.1}", value as f64 / 1000.).into_bytes(),
        _ => (value / 1000).to_string().into_bytes(),
    }
}

fn axes(p: &mut Pass, parent: usize, icon: usize, data: &Ledger, max: i32) -> Result<()> {
    let w = p.widgets();
    let Some(years) = data.years else { return Ok(()) };
    let pair = |at, method| -> Result<[i32; 2]> {
        let mut out = [0i32; 2];
        w.call(at, method, &[at, out.as_mut_ptr() as usize])?;
        Ok(out)
    };
    let [width, height] = pair(icon, GRAPH_SIZE)?;
    let [x, y] = pair(icon, GRAPH_ORIGIN)?;
    for i in 0..10 {
        let at = ledger::LABEL.call(w.m, [i, parent, c"ledger_default_textbox_right".as_ptr() as usize])?;
        w.check()?;
        if at == 0 {
            continue;
        }
        let [label_width, label_height] = pair(at, LABEL_SIZE)?;
        let tick = (i % 5 + 1) as i32;
        let (dx, dy, value) = if let Some(year) = years.get(i) {
            (tick * (width / 5), height, year.to_string().into_bytes())
        } else {
            (-15, (5 - tick) * (height / 5), scale(data.table, max, tick))
        };
        let pos = eu4_harmony_core_domain::input::GuiPos::new(x + dx - label_width, y + dy + label_height / 2);
        w.set(at, ledger::LABEL_POS, &[at, std::ptr::from_ref(&pos) as usize])?;

        p.field_at(Label(at), LabelNode::new(c"ledger_default_textbox_right", Some(&value), TipSpec::Empty))?;
    }
    Ok(())
}

pub(super) fn show(p: &mut Pass, h: &mut Host, lines: Option<GuiWindow>, legend: Option<GuiWindow>, data: &Ledger, indices: &[usize]) -> Result<()> {
    let (Some(lines), Some(legend)) = (lines, legend) else { return Ok(()) };
    let lines = lines.addr();
    let w = p.widgets();
    let mut legend = p.at_window(legend);
    if let Some(mut controls) = legend.subwindow(b"ledger_linegraph_legend_buttons", None)? {
        for (name, mask) in [(c"linegraph_neighbours", 64), (c"linegraph_enemies", 128 | 4), (c"linegraph_friends", 1 | 8), (c"linegraph_clear", 0)] {
            controls.local(name, Local::SeriesGroup(mask), TipSpec::Empty)?;
        }
    }
    let mut selected = vec![false; data.lines.len().max(h.chart.count)];
    let mut max = 1000;

    let mut choices = Vec::with_capacity(indices.len());
    for &i in indices {
        let line = &data.lines[i];
        let nation = line.nation.and_then(|n| data.nations.get(n));
        let key = nation.map_or(i, |n| n.tag.0 as usize);
        let entry = h.chart.choices.entry(key).or_insert((line.selected, 0));
        entry.1 = nation.map_or(0, |n| n.groups);
        let visible = entry.0;
        selected[i] = visible;
        if visible {
            max = max.max(line.series.iter().copied().max().unwrap_or(0))
        }

        choices.push((key, visible));
    }
    legend.page_rows(b"legend_list", h.query, b"ledger_legend_entry", indices.iter().copied(), |p, i| {
        let (key, visible) = choices[i];
        if let Some(cell) = data.lines[indices[i]].cells.first() {
            Color::new(w, cell)?.legend(p)?;
            p.text(c"ledger_default_textbox", cell.text.as_bytes())?;
        }
        p.button(ButtonNode::local(c"ledger_legend_checkbox", Local::Series(key), TipSpec::Empty).frame(1 + i32::from(visible)))?;
        Ok(())
    })?;
    let range = max as f32 / 1000.;
    for (i, visible) in selected.into_iter().enumerate() {
        let icon = ICON.target().call(w.m, [i, lines, c"ledger_linechart".as_ptr() as usize, b'l' as usize])?;
        w.check()?;
        if icon == 0 {
            continue;
        }
        if i == 0 {
            axes(p, lines, icon, data, max)?;
        }
        let Some(line) = data.lines.get(i).filter(|_| visible) else {
            w.visible(icon, false)?;
            continue;
        };
        let graph = w.call(icon, GET_CHART, &[icon])?;
        if graph == 0 {
            continue;
        }
        let color = Color::new(w, &line.cells[0])?;
        let samples = line.series.iter().map(|&value| Sample { value, reserved: 0, color }).collect::<Vec<_>>();
        let span = samples.as_ptr_range();
        let vector = [span.start, span.end, span.end];
        w.m.write(graph + CHART_RANGE, &range.to_ne_bytes())?;
        SAMPLES.target().call(w.m, [graph, vector.as_ptr() as usize])?;
        w.check()?;
        w.visible(icon, true)?;
    }
    h.chart.count = data.lines.len();
    Ok(())
}

#[cfg(test)]
#[test]
fn series_groups_and_individual_choices_use_country_identity() {
    let mut chart = Chart::default();
    chart.choices.insert(10, (false, 64));
    chart.choices.insert(12, (true, 4));
    chart.group(64);
    assert!(chart.choices[&10].0);
    assert!(!chart.choices[&12].0);
    chart.toggle(12);
    assert!(chart.choices[&12].0);
    chart.group(0);
    assert!(chart.choices.values().all(|v| !v.0));
    chart.clear();
    assert!(chart.choices.is_empty());
}

#[cfg(test)]
#[test]
fn pie_charts_scale_radius_and_grid_positions_by_column_count() {
    // 4 pie charts use 2 columns (`div = 2`), `radius = (800 / 2) * 0.2 = 80`, `span = 200`.
    assert_eq!(pie_grid_geometry(4, 2, 800, [90, 90], 180, 0), (80, [170, 90]));
    assert_eq!(pie_grid_geometry(4, 2, 800, [90, 90], 180, 1), (80, [550, 90]));
    assert_eq!(pie_grid_geometry(4, 2, 800, [90, 90], 180, 2), (80, [170, 290]));
    assert_eq!(pie_grid_geometry(4, 2, 800, [90, 90], 180, 3), (80, [550, 290]));
}
