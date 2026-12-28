//! World-side inputs for 0x12dd610. Only the producer visits provinces and
//! country colors. Ordered draws add the GUI's marks after camera culling.
use super::classify::{Inputs, Province as Mark};
use super::segments::Segments;
use super::{GEOMETRY_EPOCH, RECORDS};
use crate::drawing::{map, panels::ProvinceId, producing_layers, APP, FRAME_DRAWN, PDX_MAP};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::campaign::globals::MAP;
use eu4_harmony_core_native::objects::{Application, InGameIdler, Map, Province, World};
use eu4_harmony_core_native::points::{GameFunction, Point};
use std::sync::atomic::Ordering;

const BORDERS: usize = 0x1270;
const REBUILD: GameFunction<1> = GameFunction::at(0x12dd0c0);
const MARKS: usize = 0xb8;
const FLAGS: usize = MARKS + 8;
const FLAG_COUNT: usize = MARKS + 0x14;
const GROUPS: usize = 0xd8;
const GROUP_COUNT: usize = MARKS + 0x2c;
const COUNTRIES: usize = MARKS + 0x38;
const COUNTRY_WORDS: usize = MARKS + 0x44;
const COUNTRY_LIMIT: usize = 0x300;
const SELECTED_ID: usize = 0x308;
const SHOW_GROUP: usize = 0x30c;
const ALTERNATE: usize = 0x30d;
const KEEP_TEMPORARY: usize = MARKS + 0x256;
const SPECIAL_PROVINCE: usize = 0x110;
const SPECIAL_COLOR: usize = 0x120;
const INDEX_SPACE: usize = u16::MAX as usize + 1;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10a5be4, "48 8b 4b 58", "graphical map's layer collection").uses(&[PDX_MAP]),
        Point::keep(0x12db1d5, "48 8d 8b 70 12 00 00 48 8b d6 e8 cc 21 00 00", "province border layer prepared").uses(&[BORDERS]),
        Point::keep(REBUILD, "48 89 4c 24 08 53 55 56 57 41 55", "province border records rebuilt"),
        Point::keep(FRAME_DRAWN, "49 8d 8d b8 00 00 00 e8 53 53 60 00", "temporary map highlights cleared after drawing").uses(&[MARKS]),
        Point::keep(0xe1ac80, "48 83 ec 28 80 b9 56 02 00 00 00 4c 8b d9 75 25 ba 04 00 00 00 e8 96 03 00 00 49 63 43 44 33 d2 49 8b 4b 38", "temporary map highlights cleared")
            .uses(&[KEEP_TEMPORARY - MARKS, COUNTRIES - MARKS, COUNTRY_WORDS - MARKS, 4]),
        Point::keep(0xe1b030, "48 8b 41 08 45 33 d2 4c 63 41 14", "temporary province highlight bit cleared").uses(&[FLAGS - MARKS, FLAG_COUNT - MARKS]),
        Point::keep(0x12dda90, "4c 63 42 20 49 8b c8 49 03 8b c0 00 00 00 80 7a 18 00 0f b6 01 74 0d 0c 01 88 01 45 89 83 08 03 00 00 eb 04 24 fe 88 01 48 81 c2 10 2e 00 00 49 3b d1 75 cc", "selection projected into province marks")
            .uses(&[Province::ID, FLAGS, Province::SELECTED, SELECTED_ID, Province::SIZE]),
        Point::keep(0x12ddac7, "41 0f b6 83 0d 03 00 00 41 0f b6 93 0c 03 00 00", "border display flags").uses(&[ALTERNATE, SHOW_GROUP]),
        Point::keep(0x12ddb0c, "49 8b 83 c0 00 00 00 0f b7 39 0f b7 71 02 44 0f b6 34 07 44 0f b6 24 06", "border classifier province flags").uses(&[FLAGS]),
        Point::keep(0xe1ac17, "89 6f 2c 4c 8b 90 f8 06 00 00", "province group count").uses(&[GROUP_COUNT - MARKS]),
        Point::keep(0x12ddb38, "49 8b 93 d8 00 00 00 4d 63 83 08 03 00 00", "border classifier group inputs").uses(&[GROUPS, SELECTED_ID]),
        Point::keep(0x12ddb75, "48 8b 8b a8 1c 00 00 48 69 c7 10 2e 00 00 48 8b 94 08 68 04 00 00 48 69 c6 10 2e 00 00 48 c1 ea 20 4c 8b 84 08 68 04 00 00 49 c1 e8 20 66 41 3b d0", "border endpoint owner tags")
            .uses(&[World::PROVINCES, Province::SIZE, Province::OWNER]),
        Point::keep(0x12ddba8, "41 8b 9b 00 03 00 00", "border classifier country highlight limit").uses(&[COUNTRY_LIMIT]),
        Point::keep(0x12ddbb6, "49 8b 83 f0 00 00 00", "border classifier first country highlight").uses(&[COUNTRIES]),
        Point::keep(0x12ddbd9, "49 8b 83 f0 00 00 00", "border classifier second country highlight").uses(&[COUNTRIES]),
        Point::keep(0x12ddc3a, "0f bf 8b 10 01 00 00", "border flash province").uses(&[SPECIAL_PROVINCE]),
        Point::keep(0x12ddc49, "48 8b 1d 28 22 06 01 48 8b 83 00 1e 00 00 83 78 2c 1a", "border classifier map mode").uses(&[World::MAP_MANAGER, InGameIdler::MODE]),
        Point::keep(0x12ddc7a, "44 0f b6 93 20 01 00 00", "border flash highlight").uses(&[SPECIAL_COLOR]),
    ]
}

#[derive(Default)]
pub(in crate::drawing) struct Snapshot {
    pub(super) geometry: Option<u64>,
    pub(super) gui_marks: bool,
    #[cfg(feature = "dev")]
    pub(super) sampled: bool,
    pub(super) segments: Segments,
    marks: Marks,
    map_mode: i32,
}

#[derive(Default)]
pub(super) struct Marks {
    provinces: Vec<Mark>,
    countries: Vec<u32>,
    country_limit: u32,
    selected: u32,
    show_group: bool,
    alternate: bool,
    special_province: i16,
    special_color: u8,
}

impl Marks {
    fn inputs<'a>(&'a self, frame: &'a Snapshot) -> Inputs<'a> {
        Inputs {
            provinces: &self.provinces,
            segments: frame.segments.segments(),
            countries: &self.countries,
            country_limit: self.country_limit,
            selected: self.selected,
            show_group: self.show_group,
            alternate: self.alternate,
            special_province: self.special_province,
            special_color: self.special_color,
            map_mode: frame.map_mode,
        }
    }

    // Temporary highlights live for one GUI frame. Take them here so they
    // neither race the producer nor persist through a paused session.
    pub(super) fn for_draw<'a>(&'a mut self, m: &Memory, idler: usize, layer: usize, frame: &'a Snapshot, selected: Option<ProvinceId>) -> Result<Inputs<'a>> {
        self.provinces.clone_from(&frame.marks.provinces);
        self.read(m, idler, self.provinces.len())?;
        self.flash(m, layer)?;
        self.select(selected);
        Ok(self.inputs(frame))
    }

    fn select(&mut self, selected: Option<ProvinceId>) {
        self.selected = selected.map_or(0, ProvinceId::get);
        for mark in &mut self.provinces {
            mark.flags &= !1;
        }
        if let Some(mark) = selected.and_then(|id| self.provinces.get_mut(id.get() as usize)) {
            mark.flags |= 1;
        } else {
            self.selected = 0;
        }
    }

    fn flash(&mut self, m: &Memory, layer: usize) -> Result<()> {
        self.special_province = m.u16(layer + SPECIAL_PROVINCE)? as i16;
        self.special_color = m.u8(layer + SPECIAL_COLOR)?;
        Ok(())
    }
}

/// Clears temporary province core flags (`0xe1b030`, bit `0x04`) and country
/// border highlight words (`0xe1ac80`) after a GUI draw unless `[idler + 0x30e]`
/// retains them, matching vanilla post-draw `0x815928`.
pub(in crate::drawing) fn clear_temporary_marks(m: &Memory, idler: usize) -> Result<()> {
    if idler == 0 || m.u8(idler + KEEP_TEMPORARY)? != 0 {
        return Ok(());
    }
    let flag_count = m.u32(idler + FLAG_COUNT)? as usize;
    if flag_count > INDEX_SPACE {
        return Err("invalid temporary border flag count".into());
    }
    let flags = m.ptr(idler + FLAGS)?;
    if flags != 0 && flag_count != 0 {
        let mut batch = [0u8; 256];
        for start in (0..flag_count).step_by(batch.len()) {
            let len = batch.len().min(flag_count - start);
            m.read_into(flags + start, &mut batch[..len])?;
            let mut dirty = false;
            for byte in &mut batch[..len] {
                if *byte & 4 != 0 {
                    *byte &= !4;
                    dirty = true;
                }
            }
            if dirty {
                m.write(flags + start, &batch[..len])?;
            }
        }
    }
    let words = m.u32(idler + COUNTRY_WORDS)? as usize;
    if words > INDEX_SPACE {
        return Err("invalid temporary border country word count".into());
    }
    let countries = m.ptr(idler + COUNTRIES)?;
    if countries != 0 && words != 0 {
        let mut batch = [0u8; 256];
        let total = words * 4;
        for start in (0..total).step_by(batch.len()) {
            let len = batch.len().min(total - start);
            m.read_into(countries + start, &mut batch[..len])?;
            if batch[..len].iter().any(|&b| b != 0) {
                batch[..len].fill(0);
                m.write(countries + start, &batch[..len])?;
            }
        }
    }
    Ok(())
}

impl Snapshot {
    pub(super) fn inputs(&self) -> Inputs<'_> {
        self.marks.inputs(self)
    }

    pub(in crate::drawing) fn capture(&mut self, m: &Memory, idler: usize, state: map::State) -> Result<()> {
        if !state.show_borders {
            *self = Self::default();
            return Ok(());
        }
        let world = World::current(m)?.ok_or("missing world for borders")?;
        if world.map_manager(m)?.map(|manager| manager.addr()) != Some(idler) {
            return Err("border interface changed during preparation".into());
        }
        let map = m.ptr(m.at(MAP))?;
        let first = m.ptr(map + Map::PROVINCES)?;
        let count = containers::span(first, m.ptr(map + Map::PROVINCES + 8)?, Province::SIZE, INDEX_SPACE)?;
        if count == 0 || first != world.provinces(m)? {
            return Err("border province arrays disagree".into());
        }
        let graphical_map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
        let layer = m.ptr(graphical_map + PDX_MAP)?.checked_add(BORDERS).ok_or("invalid border layer")?;
        self.geometry = Some(GEOMETRY_EPOCH.load(Ordering::Acquire));
        // The four explicit refresh routes still run in place. Move only the
        // lazy rebuild out of drawing, with the same empty-vector predicate.
        if m.ptr(layer + RECORDS)? == m.ptr(layer + RECORDS + 8)? {
            REBUILD.call(m, [layer])?;
        }
        self.map_mode = state.mode;
        self.segments.capture(m, layer, self.map_mode)?;
        // The culling loop drops segments with a zero endpoint. A nonzero
        // endpoint outside the province array cannot be classified safely.
        if self.segments.segments().iter().any(|s| s.left != 0 && s.right != 0 && usize::from(s.left.max(s.right)) >= count) {
            return Err("border endpoint outside province array".into());
        }
        self.gui_marks = producing_layers();
        if self.gui_marks {
            // The native comparison also projects into the idler and uses
            // the camera. Leave both paths to exclusive preparation.
            #[cfg(feature = "dev")]
            {
                self.sampled = false;
            }
            return self.marks.capture_owners(m, first, count);
        }
        self.marks.flash(m, layer)?;
        let projection = self.marks.capture_marks(m, idler, first, count)?;
        // A sampled native pass projects the same selection independently.
        // Compare its side effects before doing any writes of our own.
        #[cfg(feature = "dev")]
        {
            self.sampled = super::reference::verify(m, self, idler, layer)?;
            if self.sampled {
                return projection.check(m, idler, &self.marks);
            }
        }
        projection.apply(m, idler, &self.marks)
    }
}

impl Marks {
    fn read(&mut self, m: &Memory, idler: usize, count: usize) -> Result<usize> {
        let flags = m.ptr(idler + FLAGS)?;
        let flag_count = m.u32(idler + FLAG_COUNT)? as usize;
        let words = m.u32(idler + COUNTRY_WORDS)? as usize;
        self.country_limit = m.u32(idler + COUNTRY_LIMIT)?;
        if flag_count < count || flag_count > INDEX_SPACE || words > INDEX_SPACE || self.country_limit as usize > words * 32 {
            return Err(format!("invalid border marks: {flag_count} flags, {count} provinces, {words} country words, limit {}", self.country_limit));
        }
        self.show_group = m.u8(idler + SHOW_GROUP)? != 0;
        self.alternate = m.u8(idler + ALTERNATE)? != 0;
        let groups = if self.show_group {
            if !(count..=INDEX_SPACE).contains(&(m.u32(idler + GROUP_COUNT)? as usize)) {
                return Err("invalid province group count".into());
            }
            m.ptr(idler + GROUPS)?
        } else {
            0
        };
        self.countries.resize(words, 0);
        if words != 0 {
            // SAFETY: u32 has no padding or invalid bit patterns. The buffer
            // is exclusively borrowed for the duration of the guarded copy.
            let bytes = unsafe { std::slice::from_raw_parts_mut(self.countries.as_mut_ptr().cast::<u8>(), words * 4) };
            m.read_into(m.ptr(idler + COUNTRIES)?, bytes)?;
        }
        self.provinces.resize(count, Mark::default());
        // Read contiguous GUI arrays in batches, keeping all guarded copies
        // off the inner loop over visible segments.
        let mut flags_batch = [0u8; 256];
        let mut groups_batch = [[0u8; 4]; 256];
        for (index, marks) in self.provinces.chunks_mut(flags_batch.len()).enumerate() {
            let start = index * flags_batch.len();
            m.read_into(flags + start, &mut flags_batch[..marks.len()])?;
            if self.show_group {
                m.read_into(groups + start * 4, groups_batch[..marks.len()].as_flattened_mut())?;
            }
            for (i, mark) in marks.iter_mut().enumerate() {
                mark.flags = flags_batch[i];
                mark.group = i32::from_le_bytes(groups_batch[i]);
            }
        }
        Ok(flags)
    }

    fn capture_owners(&mut self, m: &Memory, first: usize, count: usize) -> Result<()> {
        self.provinces.resize(count, Mark::default());
        for (index, mark) in self.provinces.iter_mut().enumerate() {
            let p = Province::at_index(first, index).ok_or("invalid border province")?;
            mark.owner = p.owner(m)?.index();
        }
        Ok(())
    }

    fn capture_marks(&mut self, m: &Memory, idler: usize, first: usize, count: usize) -> Result<Projection> {
        let flags = self.read(m, idler, count)?;
        self.capture_owners(m, first, count)?;
        // Owners are indexed by storage position. The selection scan uses
        // the ID field instead, with the last selected ID winning in scan order.
        let mut projection = Projection { flags, changed: Vec::new() };
        self.selected = 0;
        for index in 0..count {
            let p = Province::at_index(first, index).ok_or("invalid selection province")?;
            let id = p.id(m)? as usize;
            let selected = p.selected(m)?;
            let mark = self.provinces.get_mut(id).ok_or("invalid province ID in border selection")?;
            let projected = (mark.flags & !1) | u8::from(selected);
            if selected {
                self.selected = id as u32;
            }
            if projected != mark.flags {
                projection.changed.push(id as u16);
                mark.flags = projected;
            }
        }
        Ok(projection)
    }
}

// Exists only while the producer owns the world. The published snapshot
// retains neither the destination nor a list of changes.
struct Projection {
    flags: usize,
    changed: Vec<u16>,
}

impl Projection {
    fn apply(self, m: &Memory, idler: usize, frame: &Marks) -> Result<()> {
        for id in self.changed {
            let index = usize::from(id);
            m.write_in_process(self.flags + index, &[frame.provinces[index].flags])?;
        }
        m.write_in_process(idler + SELECTED_ID, &frame.selected.to_le_bytes())
    }

    #[cfg(any(test, feature = "dev"))]
    fn check(&self, m: &Memory, idler: usize, frame: &Marks) -> Result<()> {
        if m.u32(idler + SELECTED_ID)? != frame.selected {
            return Err("native border selection differs from snapshot".into());
        }
        for (i, province) in frame.provinces.iter().enumerate() {
            if m.u8(self.flags + i)? != province.flags {
                return Err(format!("native border marks differ at province {i}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field<const N: usize>(data: &mut [u8], at: usize, bytes: [u8; N]) {
        data[at..at + N].copy_from_slice(&bytes);
    }

    #[test]
    fn gui_selection_replaces_previous_marks_and_tracks_temporary_highlights_without_writes() {
        let m = Memory { base: 0 };
        let mut idler = [0u8; ALTERNATE + 1];
        let mut flags = [0u8, 1, 2, 5];
        let groups = [0i32, 11, 12, 13];
        field(&mut idler, FLAGS, (flags.as_mut_ptr() as usize).to_le_bytes());
        field(&mut idler, FLAG_COUNT, 4u32.to_le_bytes());
        field(&mut idler, GROUPS, (groups.as_ptr() as usize).to_le_bytes());
        field(&mut idler, GROUP_COUNT, 4u32.to_le_bytes());
        field(&mut idler, SELECTED_ID, 1u32.to_le_bytes());
        idler[SHOW_GROUP] = 1;
        let layer = [0u8; SPECIAL_COLOR + 1];
        let at = idler.as_ptr() as usize;
        let layer = layer.as_ptr() as usize;
        let mut frame = Snapshot::default();
        frame.marks.provinces = vec![Mark::default(); 4];
        frame.marks.provinces[1].owner = 42;
        frame.marks.provinces[1].flags = 1;
        frame.marks.selected = 1;
        let mut gui = Marks::default();
        let inputs = gui.for_draw(&m, at, layer, &frame, ProvinceId::new(2)).unwrap();
        assert_eq!(inputs.selected, 2);
        assert_eq!(inputs.provinces[inputs.selected as usize].group, 12);
        assert_eq!(inputs.provinces[1].owner, 42);
        assert_eq!(inputs.provinces[1].flags, 0);
        assert_eq!(inputs.provinces[2].flags, 3);
        assert_eq!(inputs.provinces[3].flags, 4);
        assert_eq!(flags, [0, 1, 2, 5]);
        flags[3] = 1;
        for selection in [None, ProvinceId::new(4)] {
            let inputs = gui.for_draw(&m, at, layer, &frame, selection).unwrap();
            assert_eq!(inputs.selected, 0);
            assert_eq!(inputs.provinces[2].flags, 2);
            assert_eq!(inputs.provinces[3].flags, 0);
        }
        assert_eq!(m.u32(at + SELECTED_ID).unwrap(), 1);
        assert_eq!(frame.inputs().selected, 1);
        assert_eq!(frame.inputs().provinces[1].flags, 1);
        assert_eq!(flags, [0, 1, 2, 1]);
    }

    #[test]
    fn projection_uses_id_order_for_selection_and_storage_order_for_owners() {
        let m = Memory { base: 0 };
        let mut idler = [0u8; ALTERNATE + 1];
        let mut flags = [1u8, 2, 4];
        let mut words = [1u32 << 31, 1];
        let groups = [10i32, 20, 30];
        field(&mut idler, FLAGS, (flags.as_mut_ptr() as usize).to_le_bytes());
        field(&mut idler, FLAG_COUNT, 3u32.to_le_bytes());
        field(&mut idler, GROUPS, (groups.as_ptr() as usize).to_le_bytes());
        field(&mut idler, GROUP_COUNT, 3u32.to_le_bytes());
        field(&mut idler, COUNTRIES, (words.as_ptr() as usize).to_le_bytes());
        field(&mut idler, COUNTRY_WORDS, 2u32.to_le_bytes());
        field(&mut idler, COUNTRY_LIMIT, 33u32.to_le_bytes());
        idler[SHOW_GROUP] = 1;
        let mut provinces = vec![0u8; 3 * Province::SIZE];
        for (i, id) in [0u32, 2, 1].into_iter().enumerate() {
            let offset = i * Province::SIZE;
            field(&mut provinces, offset + Province::ID, id.to_le_bytes());
            field(&mut provinces, offset + Province::OWNER, (((i + 30) as u64) << 32).to_le_bytes());
            provinces[offset + Province::SELECTED] = u8::from(i > 0);
        }
        let mut frame = Marks::default();
        let at = idler.as_mut_ptr() as usize;
        let first = provinces.as_ptr() as usize;
        let projection = frame.capture_marks(&m, at, first, 3).unwrap();
        assert_eq!(flags, [1, 2, 4]);
        assert_eq!(frame.selected, 1);
        assert!(projection.check(&m, at, &frame).is_err());
        projection.apply(&m, at, &frame).unwrap();
        assert_eq!(flags, [0, 3, 5]);
        assert_eq!(m.u32(at + SELECTED_ID).unwrap(), 1);
        assert_eq!(frame.provinces[1].owner, 31);
        assert_eq!(frame.provinces[1].group, 20);
        assert!(frame.capture_marks(&m, at, first, 3).unwrap().changed.is_empty());

        // A post-draw clear must not change published flags or country words.
        flags.fill(0);
        words.fill(0);
        provinces.fill(0);
        assert_eq!(frame.provinces[2].flags, 5);
        assert_eq!(frame.provinces[2].owner, 32);
        assert_eq!(frame.countries, [1u32 << 31, 1]);
        idler[SHOW_GROUP] = 0;
        let at = idler.as_mut_ptr() as usize;
        let first = provinces.as_ptr() as usize;
        frame.capture_marks(&m, at, first, 3).unwrap().apply(&m, at, &frame).unwrap();
        assert_eq!(frame.selected, 0);
        assert_eq!(frame.provinces[1].group, 0);
        assert_eq!(frame.countries, [0, 0]);
        assert!(frame.provinces.iter().all(|p| p.flags == 0));
    }

    #[test]
    fn inconsistent_array_lengths_are_rejected_before_projection() {
        let m = Memory { base: 0 };
        let mut idler = [0u8; ALTERNATE + 1];
        let mut frame = Marks::default();
        let at = idler.as_mut_ptr() as usize;
        field(&mut idler, FLAG_COUNT, 2u32.to_le_bytes());
        field(&mut idler, SELECTED_ID, 7u32.to_le_bytes());
        idler[SHOW_GROUP] = 1;
        assert!(frame.capture_marks(&m, at, 1, 2).err().unwrap().contains("group count"));
        field(&mut idler, COUNTRY_LIMIT, 1u32.to_le_bytes());
        assert!(frame.capture_marks(&m, at, 1, 2).err().unwrap().contains("country words"));
        assert_eq!(m.u32(at + SELECTED_ID).unwrap(), 7);
    }

    #[test]
    fn temporary_marks_render_for_one_draw_and_clear_unless_retained() {
        let m = Memory { base: 0 };
        let mut idler = [0u8; KEEP_TEMPORARY + 1];
        let mut flags = [0u8, 1, 6, 5];
        let mut words = [0x12u32, 0x8000_0001];
        field(&mut idler, FLAGS, (flags.as_mut_ptr() as usize).to_le_bytes());
        field(&mut idler, FLAG_COUNT, 4u32.to_le_bytes());
        field(&mut idler, COUNTRIES, (words.as_mut_ptr() as usize).to_le_bytes());
        field(&mut idler, COUNTRY_WORDS, 2u32.to_le_bytes());
        field(&mut idler, COUNTRY_LIMIT, 64u32.to_le_bytes());
        let layer = [0u8; SPECIAL_COLOR + 1];
        let at = idler.as_mut_ptr() as usize;
        let layer = layer.as_ptr() as usize;
        let mut frame = Snapshot::default();
        frame.marks.provinces = vec![Mark::default(); 4];
        let mut gui = Marks::default();

        // Draw 1 sees both temporary country bits and province bit 0x04.
        let first = gui.for_draw(&m, at, layer, &frame, ProvinceId::new(1)).unwrap();
        assert_eq!(first.countries, &[0x12, 0x8000_0001]);
        assert_eq!(first.provinces[2].flags, 6);
        assert_eq!(first.provinces[3].flags, 4);

        // When `[idler + 0x30e] != 0`, `0xe1ac80` retains temporary marks.
        m.write(at + KEEP_TEMPORARY, &[1]).unwrap();
        clear_temporary_marks(&m, at).unwrap();
        assert_eq!(flags, [0, 1, 6, 5]);
        assert_eq!(words, [0x12, 0x8000_0001]);

        // Normal GUI frames (`[idler + 0x30e] == 0`) clear bit 0x04 and country words,
        // preserving selection/other flag bits (`0x01` and `0x02`).
        m.write(at + KEEP_TEMPORARY, &[0]).unwrap();
        clear_temporary_marks(&m, at).unwrap();
        assert_eq!(flags, [0, 1, 2, 1]);
        assert_eq!(words, [0, 0]);

        let second = gui.for_draw(&m, at, layer, &frame, ProvinceId::new(1)).unwrap();
        assert_eq!(second.countries, &[0, 0]);
        assert_eq!(second.provinces[1].flags, 1);
        assert_eq!(second.provinces[2].flags, 2);
        assert_eq!(second.provinces[3].flags, 0);
    }
}
