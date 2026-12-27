//! The chart owns its geometry. Its indices refer to the input order even
//! after the game rearranges the slices for drawing.
use super::*;
use eu4_harmony_core_native::{game_string, hooked_memory, points::GameFunction};

const ELEMENT: usize = 0x178;
const CHART: usize = 0x180;
const SIZE: usize = 0x1d0;
const MOUSE: usize = 0x60;
const POSITION: usize = 0xb8;
const PERSONALITY_CHART: usize = 0x360;
const START_ANGLE: usize = 0x20c;
const POPULATE: GameFunction<2> = GameFunction::at(0x158e7b0);
const PICK: GameFunction<4> = GameFunction::at(0x158e000);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xed052e, "ff 92 60 03 00 00", "Personality progress chart").uses(&[PERSONALITY_CHART]),
        Point::keep(0xed0537, "c7 80 0c 02 00 00 db 0f c9 3f", "Personality chart starts at a quarter turn").uses(&[START_ANGLE]),
        Point::keep(0xf2986f, "49 3b 9f 78 01 00 00", "estate chart hit element").uses(&[ELEMENT]),
        Point::keep(0xf28257, "48 8b 89 80 01 00 00", "estate chart geometry").uses(&[CHART]),
        Point::keep(0xf28261, "48 ba 20 00 00 00 20 00 00 00 ff 90 d0 01 00 00", "estate chart dimensions").uses(&[SIZE]),
        Point::keep(0xf29891, "48 8b 49 60 48 8b 01 48 8d 55 b8 ff 90 b8 00 00 00", "estate chart cursor").uses(&[MOUSE, POSITION]),
        Point::keep(POPULATE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "copy pie chart slices"),
        Point::keep(PICK, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 50 4c", "pick a pie chart slice"),
        Point::mid_hook(0x14153ac, "4c 8b e2 48 8b f1", "refresh the estate slice before tooltip selection", &CHART_CURSOR),
        Point::keep(0x14153b2, "45 33 ed 44 89 ad a0 00 00 00", "continue tooltip selection"),
    ]
}

#[repr(C)]
struct NativeSlice {
    weight: i32,
    padding: i32,
    unused: usize,
    id: i32,
    reserved: i32,
    color: [u32; 4],
    flag: u8,
    tail: [u8; 7],
}
const _: () = assert!(size_of::<NativeSlice>() == 0x30);
impl From<data::Slice> for NativeSlice {
    fn from(s: data::Slice) -> Self {
        Self { weight: s.weight, padding: 0, unused: 0, id: s.id, reserved: 0, color: s.color, flag: s.flag, tail: [0; 7] }
    }
}

pub(super) struct Chart {
    page: usize,
    element: usize,
    chart: usize,
    sequence: panels::PublicationSeq,
    slices: Box<[HoverContent]>,
    selected: Option<usize>,
}

impl Display {
    pub(super) fn clear_pie(&mut self) {
        if let Some(chart) = self.pie.take() {
            tooltips::retire_host(HostWindowId::from_addr(chart.page));
        }
    }
}

pub(crate) fn pick_slice(m: &Memory, chart: usize, cursor: eu4_harmony_core_domain::input::GameCursor) -> Option<usize> {
    let [x, y] = cursor.xy();
    let cursor = x as u32 as usize | ((y as u32 as usize) << 32);
    let mut index = -1i32;
    let mut weight = 0i32;
    let hit = PICK.call(m, [chart, cursor, &raw mut index as usize, &raw mut weight as usize]).ok()?;
    (hit as u8 != 0).then_some(index as usize)
}

impl Chart {
    fn pick(&self, m: &Memory, cursor: usize) -> Option<usize> {
        if m.ptr(self.page + CHART).ok()? != self.chart || m.ptr(self.page + ELEMENT).ok()? != self.element {
            return None;
        }
        pick_slice(m, self.chart, game_cursor(cursor as u64)).filter(|&index| index < self.slices.len())
    }

    // Keep the chart separate from the root's fixed bindings. Moving within
    // one element can change its text without a new publication.
    fn select(&mut self, m: &Memory, cursor: usize) {
        let index = self.pick(m, cursor);
        if self.selected == index {
            return;
        }
        let host = HostWindowId::from_addr(self.page);
        self.selected = None;
        if let Some(i) = index {
            let tips = BTreeMap::from([(DisplayedObjectId::from_addr(self.element), self.slices[i].clone())]);
            if tooltips::publish_host(host, self.sequence, tips) {
                self.selected = index;
            }
        } else {
            tooltips::retire_host(host);
        }
    }
}

fn mouse_position(m: &Memory, page: usize) -> Option<usize> {
    let idler = m.ptr(page + hooks::IDLER).ok()?;
    if idler == 0 {
        return None;
    }
    let mouse = m.ptr(idler + MOUSE).ok()?;
    if mouse == 0 {
        return None;
    }
    let mut cursor = 0usize;
    m.call(m.vslot(mouse, POSITION).ok()?, &[mouse, &raw mut cursor as usize]).ok()?;
    Some(cursor)
}

impl View<'_> {
    pub(super) fn personality_chart(&self, icon: usize, progress: i32) -> Result<()> {
        let chart = self.widgets.call(icon, PERSONALITY_CHART, &[icon])?;
        if chart == 0 {
            return Ok(());
        }
        let m = self.widgets.m;
        m.write(chart + START_ANGLE, &std::f32::consts::FRAC_PI_2.to_ne_bytes())?;
        let slice = |weight, color: [f32; 4]| NativeSlice::from(data::Slice { weight, id: 0x165, color: color.map(f32::to_bits), flag: 0 });
        let slices = [slice(100 - progress, [0.65, 0.23, 0.23, 1.0]), slice(progress, [0.23, 0.65, 0.23, 1.0])];
        let range = slices.as_ptr_range();
        let pair = [range.start, range.end];
        POPULATE.call(m, [chart, pair.as_ptr() as usize])?;
        self.widgets.check()
    }

    pub(super) fn pie(&mut self, page: usize, c: &data::Estates) -> Result<()> {
        self.widgets.check()?;
        let m = self.widgets.m;
        let element = m.ptr(page + ELEMENT)?;
        let chart = m.ptr(page + CHART)?;
        if element == 0 || chart == 0 {
            return Ok(());
        }
        self.widgets.set(chart, SIZE, &[chart, 0x20_0000_0020])?;
        let buf: Vec<NativeSlice> = c.estates.iter().map(|e| e.slice).chain([c.slice]).map(Into::into).collect();
        let range = buf.as_ptr_range();
        let pair = [range.start, range.end];
        POPULATE.call(m, [chart, pair.as_ptr() as usize])?;
        self.widgets.check()?;
        let slices = c
            .estates
            .iter()
            .map(|e| HoverContent::new(e.share_tip.main.clone(), e.share_tip.delayed.clone()))
            .chain([HoverContent::new(c.share_tip.main.clone(), GameText::empty())])
            .collect();
        let mut state = Chart { page, chart, element, sequence: self.sequence, slices, selected: None };
        if let Some(cursor) = mouse_position(m, page) {
            state.select(m, cursor)
        }
        self.display.pie = Some(state);
        Ok(())
    }
}

pub(super) fn hover(page: usize, out: usize, hit: usize) -> Option<usize> {
    if !panels::on_gui_thread() || hit == 0 {
        return None;
    }
    let m = hooked_memory();
    let tip = DISPLAYS.with_borrow(|pages| {
        let chart = pages.get(&13)?.pie.as_ref()?;
        if chart.page != page || hit != chart.element || panels::pass::display_sequence() != Some(chart.sequence) {
            return None;
        }
        Some(mouse_position(&m, page).and_then(|pos| chart.pick(&m, pos)).map(|index| chart.slices[index].clone()))
    })?;
    let out = tooltips::empty(out);
    let Some(tip) = tip else { return Some(out) };
    let _ = game_string::append_checked(&m, out, tip.main.as_bytes());
    let _ = game_string::append_checked(&m, out + game_string::OBJECT, tip.delayed.as_bytes());
    Some(out)
}

// Ordered presentation resolves the hit directly from published controls,
// bypassing the page provider. Use the cursor passed to the scene test.
fn game_cursor(packed: u64) -> eu4_harmony_core_domain::input::GameCursor {
    eu4_harmony_core_domain::input::GameCursor::from_raw([packed as i32, (packed >> 32) as i32])
}

fn refresh(cursor: usize) {
    if cursor == 0 || !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
        return;
    }
    let m = hooked_memory();
    let Ok(pos) = m.u64(cursor) else { return };
    panels::provinces::trade_cursor(&m, game_cursor(pos));
    DISPLAYS.with_borrow_mut(|pages| {
        let Some(chart) = pages.get_mut(&13).and_then(|d| d.pie.as_mut()) else { return };
        if panels::pass::display_sequence() == Some(chart.sequence) {
            chart.select(&m, pos as usize);
        }
    });
}

mid_hook! { CHART_CURSOR(ctx) -> Continue = 0x14153b2 => {
    refresh(ctx.rdx);
    ctx.r12 = ctx.rdx;
    ctx.rsi = ctx.rcx;
    Exit::Continue
}}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn moving_across_slices_replaces_both_strings_without_a_new_publication() {
        extern "C" fn pick(_: usize, pos: usize, index: &mut i32, _: &mut i32) -> usize {
            *index = pos as i32;
            if pos == 0x100 {
                *index = 0;
                0x100
            } else {
                0x101
            }
        }
        let _guard = panels::test_publication_lock();
        let bus = panels::panel_bus();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(panels::Revision::new(1), |_| Ok(())).unwrap();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        image.function(PICK.rva(), pick as *const ());
        let m = image.memory();
        let _pass = panels::GuiPassGuard::enter(m, None);
        let page = Object::new(0x200).u64(CHART, 1).u64(ELEMENT, 2);
        let hit = DisplayedObjectId::from_addr(2);
        let estate = HoverContent::new(GameText::from_bytes("Estate").unwrap(), GameText::from_bytes("Influence").unwrap());
        let crown = HoverContent::new(GameText::from_bytes("Crown").unwrap(), GameText::empty());
        let mut chart = Chart {
            page: page.at(),
            element: 2,
            chart: 1,
            sequence: panels::pass::display_sequence().unwrap(),
            slices: Box::new([estate.clone(), crown.clone()]),
            selected: None,
        };
        for miss in [0x100, 2, usize::MAX] {
            chart.select(m, 0);
            assert_eq!(tooltips::lookup(hit), Some(estate.clone().into()));
            chart.select(m, 1);
            assert_eq!(tooltips::lookup(hit), Some(crown.clone().into()));
            chart.select(m, miss);
            assert!(tooltips::lookup(hit).is_none());
        }
        chart.select(m, 0);
        page.set(CHART, &3usize.to_ne_bytes());
        chart.select(m, 0);
        assert!(tooltips::lookup(hit).is_none());
    }
}
