//! Unit places advance with the simulation. The GUI owns the ribbon and its sweep.
use super::*;
use crate::drawing::{
    self,
    icons::province::{MARKERS, MARKER_COUNT, MARKER_SIZE},
    panels,
};
use eu4_harmony_core_native::{
    game_heap, game_string, mid_hook,
    objects::campaign::functions::{UNIT_PLACE_OFFSET, UNIT_SPLINE_SEGMENT_SEARCH},
    points::GameFunction,
};

pub(in crate::drawing) const UPDATE: GameFunction<2> = GameFunction::at(0x1447cf0);
pub(in crate::drawing) const SLOT: GameFunction<1> = GameFunction::at(0x1326c60);
pub(in crate::drawing) const POSITION: GameFunction<2> = GameFunction::at(0x1449020);
const ANCHOR_SLOT: GameFunction<1> = GameFunction::at(0x1329730);
const STYLE: GameFunction<1> = GameFunction::at(0x1447ac0);
const PATH_FN: usize = 0x2349650;
const SAMPLE: usize = 0x1449210;
const GRAPHICAL_MAP: usize = 0x2340078;
const PLACE: usize = 0x1a8;
const SPLINE: usize = 8;
const LENGTH: usize = 0x10;
const TARGET: usize = 0x28;
const OFFSET: usize = UNIT_PLACE_OFFSET;
const ADVANCE: usize = 0x34;
const PATH: usize = 0x58;
const ARROW: usize = 0x70;
const FLAG: usize = 0x78;
const FIRST_POSITION: usize = 0x3e;

#[derive(Default)]
pub(super) struct Position {
    pub slot: u8,
    pub words: [u32; 3],
}

pub(super) struct Capture<'a> {
    m: &'a Memory,
    dt: Option<f32>,
    settling: bool,
    path: [usize; 3],
    arrows: Vec<PublishedUnitArrow>,
    bytes: usize,
}

impl Drop for Capture<'_> {
    fn drop(&mut self) {
        if let Err(e) = game_heap::free_vector(self.m, self.path) {
            log_once!("drawing: could not release the movement path: {e}");
        }
    }
}

impl<'a> Capture<'a> {
    pub(super) fn new(m: &'a Memory, dt: Option<f32>) -> Self {
        Self { m, dt, settling: false, path: [0; 3], arrows: Vec::new(), bytes: 0 }
    }

    pub(super) fn finish(mut self) -> (PublishedMovementArrows, bool) {
        (PublishedMovementArrows { entries: std::mem::take(&mut self.arrows).into_boxed_slice() }, self.settling)
    }

    pub(super) fn advance(&mut self, u: Unit, id: MapUnitId, province: ProvinceId, owned: bool) -> GResult<Position> {
        let m = self.m;
        let Some(dt) = self.dt else { return Ok(Position::default()) };
        let place = m.ptr(u.addr() + PLACE)?;
        if place == 0 {
            return Ok(Position::default());
        }
        let before = f32::from_bits(m.u32(place + OFFSET)?);
        let before_spline = m.ptr(place + SPLINE)?;
        // The second argument travels in xmm1.
        let update: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(m.at(UPDATE)) };
        unsafe { update(place, dt) };
        let after = f32::from_bits(m.u32(place + OFFSET)?);
        let after_spline = m.ptr(place + SPLINE)?;
        self.settling |= after.is_finite() && ((after - before).abs() > 1e-4 || (after_spline != 0 && after_spline != before_spline));
        let slot = SLOT.call(m, [u.addr()])? as u8;
        let mut words = [0u32; 3];
        POSITION.call(m, [place, words.as_mut_ptr() as usize])?;
        if owned && self.arrows.len() < MAX_PUBLISHED_ARROWS {
            self.sample(u, id, province, place, slot)?;
        }
        Ok(Position { slot, words })
    }

    fn sample(&mut self, u: Unit, id: MapUnitId, province: ProvinceId, place: usize, slot: u8) -> GResult<()> {
        let m = self.m;
        let path = m.ptr(place + PATH)?;
        let path_bytes = m.ptr(place + PATH + 8)?.saturating_sub(path);
        let spline = m.ptr(place + SPLINE)?;
        let end = m.ptr(place + SPLINE + 8)?;
        let sample_bytes = end.saturating_sub(spline);
        if path == 0 || path_bytes < 4 || !path_bytes.is_multiple_of(4) || spline == 0 || sample_bytes < 0x14 || !sample_bytes.is_multiple_of(0x14) {
            return Ok(());
        }
        let first = m.i32(path)?;
        let map = m.ptr(m.at(GRAPHICAL_MAP))?;
        if map == 0 || first < 0 || first >= m.i32(map + MARKER_COUNT)? {
            return Ok(());
        }
        let markers = m.ptr(map + MARKERS)?;
        if markers == 0 {
            return Ok(());
        }
        let position = ANCHOR_SLOT.call(m, [slot.into()])? as u32 as usize;
        let anchor = markers + first as usize * MARKER_SIZE + (position + FIRST_POSITION) * 12;
        let style_name = game_string::read(m, STYLE.call(m, [u.addr()])?)?.into_boxed_slice();
        let sample = m.ptr(m.at(PATH_FN))?;
        if sample != m.at(SAMPLE) {
            return Ok(());
        }
        m.call(sample, &[place, self.path.as_mut_ptr() as usize])?;
        let [start, finish, capacity] = self.path;
        let bytes = finish.saturating_sub(start);
        let total_bytes = bytes.saturating_add(path_bytes);
        if start == 0 || finish > capacity || bytes == 0 || !bytes.is_multiple_of(12) || total_bytes > MAX_PUBLICATION_VARIABLE_BYTES - self.bytes {
            return Ok(());
        }
        let mut provinces = Vec::with_capacity(path_bytes / 4);
        for offset in (0..path_bytes).step_by(4) {
            provinces.push(m.i32(path + offset)?);
        }
        let provinces = provinces.into_boxed_slice();
        // The game vector is private to this capture and reused only after the copy.
        let path_points = unsafe { std::slice::from_raw_parts(start as *const [u32; 3], bytes / 12) }.into();
        self.bytes += total_bytes;
        self.arrows.push(PublishedUnitArrow {
            id,
            style_name,
            provinces,
            path_points,
            anchor: [m.u32(anchor)?, m.u32(anchor + 4)?, m.u32(anchor + 8)?],
            total_len: m.u32(end - 0x14 + LENGTH)?,
            place_offset: m.u32(place + OFFSET)?,
            at_origin: first == province.get() as i32,
            target_progress: m.u32(place + TARGET)?,
            raw_advance: m.u32(place + ADVANCE)?,
            flag: m.u8(place + FLAG)?,
        });
        Ok(())
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(UPDATE, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "Advance unit movement"),
        Point::keep(SLOT, "48 89 5c 24 10 57 48 83 ec 20 48 8b b9 c0 00 00 00", "Unit stack slot"),
        Point::keep(POSITION, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9", "Unit position on the map"),
        Point::keep(ANCHOR_SLOT, "83 f9 14 0f 87 8e 00 00 00 48 63 c1", "Position index for a stack"),
        Point::keep(STYLE, "48 83 ec 28 80 b9 03 02 00 00 00", "Movement arrow style"),
        Point::keep(SAMPLE, "48 8b c4 48 89 48 08 55 53 56 57 41 54 41 55 41 56", "Build a movement path"),
        Point::keep(0x10b291c, "48 8d 05 ed 68 39 00 48 89 05 26 6d 29 01", "Install movement path sampling").uses(&[SAMPLE, PATH_FN]),
        Point::keep(
            0x14487a3,
            "48 8b 47 58 48 8b 15 ca 78 ef 00 48 63 08 85 c9 79 05 3b 4a 7c 7d 0c 4c 8d 34 89 49 c1 e6 0a 4c 03 72 70",
            "First province marker",
        )
        .uses(&[PATH, GRAPHICAL_MAP, MARKER_COUNT, MARKERS]),
        Point::keep(0x14487e7, "48 83 c1 3e 48 8d 04 49 48 8b 4f 70 f2 41 0f 10 04 86", "Position within the marker").uses(&[FIRST_POSITION]),
        Point::keep(0x1447d39, "48 8b 51 58 45 8d 67 01 48 8b 59 60", "Movement path bounds").uses(&[PATH, PATH + 8]),
        Point::keep(0x1448091, "4c 8b 47 08 49 b9 67 66 66 66 66 66 66 66 48 8b 4f 10", "Movement spline bounds").uses(&[SPLINE, SPLINE + 8]),
        Point::keep(0x14484e1, "f3 42 0f 10 4c be 10", "Cumulative distance").uses(&[LENGTH]),
        Point::keep(0x1448214, "f3 0f 11 47 28", "Movement target").uses(&[TARGET]),
        Point::keep(0x1448294, "f3 0f 11 5f 34", "Unscaled advance").uses(&[ADVANCE]),
        Point::keep(0x144815e, "88 47 78", "Movement endpoints").uses(&[FLAG]),
        Point::mid_hook(0x144804e, "4c 8b 07 45 38 70 08 74 37", "Compute progress independently of selection", &PROGRESS).uses(&[Unit::SELECTED]),
        Point::keep(0x144808e, "40 32 f6", "Clear progress eligibility"),
        Point::mid_hook(0x14480cc, "4c 39 77 70 74 5c", "Advance only native sweeps", &SWEEP).uses(&[ARROW]),
        Point::mid_hook(0x14486d7, "48 8b 77 70 44 0f 28 8c 24 80 00 00 00", "Restore the movement register without loading an arrow", &RESTORE)
            .uses(&[ARROW, 0x80]),
        Point::mid_hook(0x14486e4, "44 38 75 67 75 23", "Leave graphics to the GUI", &GRAPHICS).uses(&[0x67]),
        Point::keep(0x144870d, "48 85 f6 75 2c", "Keep or create a native movement arrow"),
        Point::keep(0x144880b, "0f 28 b4 24 a0 00 00 00 0f 28 bc 24 90 00 00 00", "Restore movement registers"),
        Point::mid_hook_after_call(0x14488cc, "48 8b 4b 70 48 85 c9", "Reset a place without touching GUI resources", &RESET).uses(&[ARROW]),
        Point::keep(0x14488d3, "74 0c 48 8b 01 8d 57 01 ff 10 48 89 7b 70", "Release a native arrow on place reset").uses(&[ARROW]),
        Point::keep(0x14488e1, "48 89 7b 20 4c 8b 43 08", "Clear movement progress"),
        Point::mid_hook(0x1327334, "0f 28 ce 48 8b 8e a8 01 00 00", "Do not advance a published place twice", &MARKER).uses(&[PLACE]),
        Point::keep(0x132733e, "e8 ad 09 12 00", "Advance the native place").uses(const { &[UPDATE.rva()] }),
        Point::mid_hook_after_call(0x10a6d77, "48 8b 05 fa 90 29 01", "Skip the native player arrow list", &SUBMIT).uses(&[drawing::WORLD]),
        Point::keep(0x10a6d7e, "0f 28 74 24 20", "Restore the marker time step").uses(&[0x20]),
    ]
}

pub(in crate::drawing) fn simulating() -> bool {
    (drawing::on_sim() || drawing::on_sim_work()) && panels::uses_ordered_inputs()
}

mid_hook! {
    PROGRESS(ctx) -> Compute = 0x1448057, Zero = 0x144808e => {
        ctx.r8 = unsafe { *(ctx.rdi as *const usize) };
        if simulating() || unsafe { *((ctx.r8 + Unit::SELECTED) as *const u8) } != ctx.r14 as u8 { Exit::Compute } else { Exit::Zero }
    }
}

mid_hook! {
    SWEEP(ctx) -> Skip = UNIT_SPLINE_SEGMENT_SEARCH, Native = 0x14480d2 => {
        if simulating() || unsafe { *((ctx.rdi + ARROW) as *const usize) } == ctx.r14 { Exit::Skip } else { Exit::Native }
    }
}

mid_hook! {
    RESTORE(ctx) -> Decide = 0x14486e4 => {
        if !simulating() {
            ctx.rsi = unsafe { *((ctx.rdi + ARROW) as *const usize) };
        }
        ctx.xmm[9] = unsafe { *((ctx.rsp() + 0x80) as *const [u8; 16]) };
        Exit::Decide
    }
}

mid_hook! {
    GRAPHICS(ctx) -> Finish = 0x144880b, Show = 0x144870d, Hide = 0x14486ea => {
        if simulating() { Exit::Finish }
        else if unsafe { *((ctx.rbp + 0x67) as *const u8) } != ctx.r14 as u8 { Exit::Show } else { Exit::Hide }
    }
}

mid_hook! {
    RESET(ctx) -> Clear = 0x14488e1, Release = 0x14488d5 => {
        ctx.rcx = if simulating() { 0 } else { unsafe { *((ctx.rbx + ARROW) as *const usize) } };
        if ctx.rcx == 0 { Exit::Clear } else { Exit::Release }
    }
}

mid_hook! {
    MARKER(ctx) -> Done = 0x1327343, Advance = 0x132733e => {
        if panels::uses_ordered_inputs() { Exit::Done } else {
            ctx.xmm[1] = ctx.xmm[6];
            ctx.rcx = unsafe { *((ctx.rsi + PLACE) as *const usize) };
            Exit::Advance
        }
    }
}

mid_hook! {
    SUBMIT(ctx) -> Sort = 0x10a6e35, Native = 0x10a6d7e => {
        if panels::uses_ordered_inputs() {
            ctx.xmm[6] = unsafe { *((ctx.rsp() + 0x20) as *const [u8; 16]) };
            Exit::Sort
        } else {
            ctx.rax = unsafe { *(eu4_harmony_core_native::hooked_memory().at(drawing::WORLD) as *const usize) };
            Exit::Native
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn movement_capture_copies_points_and_releases_the_game_vector_before_publication() {
        use std::cell::Cell;
        thread_local! {
            static BUFFER: Cell<usize> = const { Cell::new(0) };
            static RELEASED: Cell<usize> = const { Cell::new(0) };
        }
        extern "C" fn update(place: usize, seconds: f32) {
            unsafe { *((place + OFFSET) as *mut f32) = seconds }
        }
        extern "C" fn slot(_: usize) -> usize {
            3
        }
        extern "C" fn position(_: usize, out: *mut [u32; 3]) -> usize {
            unsafe { out.write([5, 6, 7]) };
            out as usize
        }
        extern "C" fn style(unit: usize) -> usize {
            unit + 0x200
        }
        extern "C" fn sample(_: usize, vector: *mut [usize; 3]) -> usize {
            let start = BUFFER.get();
            unsafe { vector.write([start, start + 36, start + 36]) };
            0
        }
        extern "C" fn release(block: usize, size: usize) -> usize {
            if block == BUFFER.get() {
                RELEASED.set(size);
            }
            0
        }
        let image = Image::new();
        let m = image.memory();
        let points = Object::new(36).u32(0, 12).u32(32, 34);
        BUFFER.set(points.at());
        RELEASED.set(0);
        let anchor = MARKER_SIZE + (FIRST_POSITION + 3) * 12;
        let markers = Object::new(2 * MARKER_SIZE).u32(anchor, 1).u32(anchor + 4, 2).u32(anchor + 8, 3);
        let map = Object::new(0x80).i32(MARKER_COUNT, 2).points_to(MARKERS, markers);
        image
            .function(UPDATE.rva(), update as *const ())
            .function(SLOT.rva(), slot as *const ())
            .function(POSITION.rva(), position as *const ())
            .function(ANCHOR_SLOT.rva(), slot as *const ())
            .function(STYLE.rva(), style as *const ())
            .function(SAMPLE, sample as *const ())
            .function(game_heap::DELETE.rva(), release as *const ())
            .u64(PATH_FN, m.at(SAMPLE) as u64)
            .u64(GRAPHICAL_MAP, map.at() as u64);
        let path = Object::new(8).i32(0, 1).i32(4, 2);
        let spline = Object::new(40).u32(36, 45);
        let place = Object::new(0x80)
            .u64(PATH, path.at() as u64)
            .u64(PATH + 8, (path.at() + 8) as u64)
            .u64(SPLINE, spline.at() as u64)
            .u64(SPLINE + 8, (spline.at() + 40) as u64)
            .u32(TARGET, 78)
            .u32(ADVANCE, 99)
            .u8(FLAG, 1);
        let unit = Object::new(0x230).points_to(PLACE, place).string(0x200, "moveArrow");
        let u = Unit::from_addr(unit.at()).unwrap();
        let id = MapUnitId { kind: MapUnitKind::Army, id: 42 };
        let province = ProvinceId::new(1).unwrap();
        let mut capture = Capture::new(m, Some(0.05));
        assert_eq!(capture.advance(u, id, province, false).unwrap().words, [5, 6, 7]);
        assert_eq!(capture.advance(u, id, province, true).unwrap().slot, 3);
        let (arrows, settling) = capture.finish();
        assert!(settling);
        assert_eq!(RELEASED.get(), 36);
        drop(points);
        let [route] = &*arrows.entries else { panic!("expected one owned route") };
        assert_eq!(route.id, id);
        assert_eq!(&*route.style_name, b"moveArrow");
        assert_eq!(&*route.provinces, &[1, 2]);
        assert_eq!(route.anchor, [1, 2, 3]);
        assert_eq!(&*route.path_points, &[[12, 0, 0], [0, 0, 0], [0, 0, 34]]);
        assert_eq!(route.total_len, 45);
        assert_eq!(route.place_offset, 0.05f32.to_bits());
        assert!(route.at_origin);
        assert_eq!(route.target_progress, 78);
        assert_eq!(route.raw_advance, 99);
        assert_eq!(route.flag, 1);

        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(Tag(1)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(1),
        };
        let mut slot = Publication::new_placeholder(root, PublicationSeq::new(1));
        let bytes = arrows.variable_bytes();
        PublicationBuilder::wrap(&mut slot).set_visuals(Default::default(), arrows).unwrap();
        assert!(slot.flags.is_some());
        assert_eq!(slot.arrows().len(), 1);
        assert!(slot.variable_bytes() >= bytes);
        slot.recycle();
        assert!(slot.flags.is_none());
        assert!(slot.arrows().is_empty());
        assert_eq!(slot.variable_bytes(), 0);

        // Redirecting an already-moving unit resets OFFSET downward (e.g. 3.5 -> 0.05)
        // and must still report settling = true so 16ms place pacing continues.
        let place_addr = m.ptr(unit.at() + PLACE).unwrap();
        m.write(place_addr + OFFSET, &3.5f32.to_bits().to_le_bytes()).unwrap();
        let mut redirect_capture = Capture::new(m, Some(0.05));
        let _ = redirect_capture.advance(u, id, province, false).unwrap();
        let (_, redirect_settling) = redirect_capture.finish();
        assert!(redirect_settling);
    }
}
