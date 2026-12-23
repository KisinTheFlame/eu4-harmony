//! The border rebuild (0x12dd0c0) leaves pointers into country storage.
//! Keep the result of its endpoint comparisons, replace each live color
//! source by a palette index, and resolve those indices only on the drawing
//! side. See docs/game/interface/map-drawing-reads.md.
use super::classify::Segment;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use std::collections::hash_map::{Entry, HashMap};

const GEOMETRY: usize = 0x80;
const MODE_FLAGS: usize = 0x98;
const RECORDS: usize = 0xc8;
const EDGE_SIZE: usize = 0x1c;
const RECORD_SIZE: usize = 0x38;
const SOURCES: usize = 8;
const COLOR: usize = 0x10;
const BATCH: usize = 128;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x12dd0dd, "48 8d 99 c8 00 00 00 48 8b 6b 08 4c 8b f1 48 8b 89 88 00 00 00", "border record and geometry vector ends")
            .uses(&[RECORDS, 8, GEOMETRY + 8]),
        Point::keep(
            0x12dd230,
            "49 8b 86 80 00 00 00 4c 8b 33 4d 03 f7 41 c6 06 00 41 0f b7 14 04 3b d7 7c 0e 41 0f b7 4c 04 02",
            "border segment province numbers",
        )
        .uses(&[GEOMETRY, 2]),
        Point::keep(0x12dd329, "4d 8d 5e 01 44 88 44 24 38 4d 8d 4e 08", "border endpoint and color outputs").uses(&[1, SOURCES]),
        Point::keep(0x12dd374, "41 88 06 4c 8b b4 24 c0 00 00 00 49 83 c4 1c 49 83 c7 38", "border type and segment strides")
            .uses(&[EDGE_SIZE, RECORD_SIZE]),
        Point::keep(0x12de917, "48 8d b1 98 00 00 00 48 8b 1e 48 8b e9 48 89 5e 08", "border map mode flag vector").uses(&[MODE_FLAGS, 8]),
        Point::keep(0x12de0b2, "49 8d 47 fc 48 a9 fc ff ff ff 75 0f 49 83 ff 06 74 09 c6 85 28 01 00 00 01", "border lists using segment colors"),
        Point::keep(0x12de260, "45 0f b7 26 49 6b dc 1c 48 03 9f 80 00 00 00 4d 6b cc 38 4c 03 8f c8 00 00 00", "border draw segment index")
            .uses(&[EDGE_SIZE, GEOMETRY, RECORD_SIZE, RECORDS]),
        Point::keep(
            0x12de28e,
            "4d 8b 51 08 49 8b 41 10 49 8b 49 18 49 8b 51 20 4d 8b 41 28 4d 8b 49 30 41 0f 10 4a 10 0f 10 60 10 44 0f 10 41 10 44 0f 10 62 10 f3 41 0f 10 40 10",
            "border draw six color sources",
        )
        .uses(&[SOURCES, COLOR, 0x18, 0x20, 0x28, 0x30]),
        Point::keep(
            0x12de2eb,
            "f3 41 0f 10 41 10 f3 0f 11 44 24 44 f3 41 0f 10 41 14 f3 0f 11 44 24 48 f3 41 0f 10 41 18 f3 0f 11 44 24 4c f3 41 0f 10 41 1c",
            "border draw final color components",
        )
        .uses(&[COLOR, COLOR + 4, COLOR + 8, COLOR + 12]),
    ]
}

type Color = [u8; 16];

fn uses_colors(kind: u8) -> bool {
    matches!(kind, 4 | 5 | 7)
}

/// The native geometry, mode flags and records are parallel vectors. The
/// final draw reads the segment index as a u16. Bound all copies accordingly.
struct Vector<const STRIDE: usize> {
    start: usize,
    count: usize,
}

impl<const STRIDE: usize> Vector<STRIDE> {
    fn read(m: &Memory, border: usize, offset: usize) -> Result<Self> {
        let mut header = [0; 16];
        m.read_into(border.checked_add(offset).ok_or("invalid border address")?, &mut header)?;
        let start = usize::from_le_bytes(header[..8].try_into().unwrap());
        let end = usize::from_le_bytes(header[8..].try_into().unwrap());
        let size = end.checked_sub(start).ok_or("reversed border vector")?;
        if (size != 0 && start == 0) || !size.is_multiple_of(STRIDE) || size / STRIDE > usize::from(u16::MAX) + 1 {
            return Err(format!("invalid border vector at +{offset:#x}: {start:#x}..{end:#x}"));
        }
        Ok(Self { start, count: size / STRIDE })
    }

    fn batch(&self, m: &Memory, first: usize, out: &mut [[u8; STRIDE]]) -> Result<()> {
        debug_assert!(first + out.len() <= self.count);
        m.read_into(self.start + first * STRIDE, out.as_flattened_mut())
    }
}

fn sources(record: &[u8; RECORD_SIZE]) -> [usize; 6] {
    std::array::from_fn(|slot| {
        let at = SOURCES + slot * 8;
        usize::from_le_bytes(record[at..at + 8].try_into().unwrap())
    })
}

fn color(m: &Memory, source: usize) -> Result<Color> {
    if source == 0 {
        return Err("null border color source".into());
    }
    let mut bytes = [0; 16];
    m.read_into(source.checked_add(COLOR).ok_or("invalid border color source")?, &mut bytes)?;
    Ok(bytes)
}

struct Style {
    endpoints: [u8; 2],
    palette: [u32; 6],
}

/// No native addresses survive capture, including in the capacity held
/// between frames. Keep the classifier's frequently accessed fields together.
#[derive(Default)]
pub(super) struct Segments {
    entries: Vec<Segment>,
    styles: Vec<Style>,
    palette: Vec<Color>,
}

impl Segments {
    pub(super) fn segments(&self) -> &[Segment] {
        &self.entries
    }

    /// Call while the world and layer are stable, after the native rebuild.
    /// Refresh even if the pointers stayed put. Country colors can change in place.
    pub(super) fn capture(&mut self, m: &Memory, border: usize, mode: i32) -> Result<()> {
        let mut indices = HashMap::with_capacity(self.palette.len());
        self.clear();
        let result = self.read(m, border, mode, &mut indices);
        if result.is_err() {
            self.clear();
        }
        result
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.styles.clear();
        self.palette.clear();
    }

    fn read(&mut self, m: &Memory, border: usize, mode: i32, indices: &mut HashMap<usize, u32>) -> Result<()> {
        let geometry = Vector::<EDGE_SIZE>::read(m, border, GEOMETRY)?;
        let records = Vector::<RECORD_SIZE>::read(m, border, RECORDS)?;
        let flags = (mode == 0x1a).then(|| Vector::<1>::read(m, border, MODE_FLAGS)).transpose()?;
        if geometry.count != records.count || flags.as_ref().is_some_and(|v| v.count != records.count) {
            return Err("border geometry, records and mode flags disagree".into());
        }

        self.entries.reserve(records.count);
        self.styles.reserve(records.count);
        // Bulk reads under SEH. Only two province numbers leave the geometry batch.
        let mut edges = [[0; EDGE_SIZE]; BATCH];
        let mut rows = [[0; RECORD_SIZE]; BATCH];
        let mut marks = [[0; 1]; BATCH];
        for first in (0..records.count).step_by(BATCH) {
            let count = BATCH.min(records.count - first);
            geometry.batch(m, first, &mut edges[..count])?;
            records.batch(m, first, &mut rows[..count])?;
            if let Some(flags) = &flags {
                flags.batch(m, first, &mut marks[..count])?;
            }
            for i in 0..count {
                let [a, b, c, d, ..] = edges[i];
                let row = &rows[i];
                let kind = row[0];
                if kind >= 9 {
                    return Err(format!("unknown border type {kind}"));
                }
                self.entries.push(Segment { left: u16::from_le_bytes([a, b]), right: u16::from_le_bytes([c, d]), kind, mode_flag: marks[i][0] });
                let mut style = Style { endpoints: [row[1], row[2]], palette: [0; 6] };
                // Other types can retain stale pointers from a previous rebuild.
                if uses_colors(kind) {
                    let addresses = sources(row);
                    for (slot, &source) in addresses.iter().enumerate() {
                        // The producer normally repeats each side's color three times.
                        style.palette[slot] = if slot > 0 && source == addresses[slot - 1] {
                            style.palette[slot - 1]
                        } else {
                            match indices.entry(source) {
                                Entry::Occupied(entry) => *entry.get(),
                                Entry::Vacant(entry) => {
                                    let index = self.palette.len() as u32;
                                    self.palette.push(color(m, source)?);
                                    *entry.insert(index)
                                }
                            }
                        };
                    }
                }
                self.styles.push(style);
            }
        }
        Ok(())
    }
}

#[repr(C, align(16))]
struct LocalColor {
    prefix: [u8; COLOR],
    bytes: Color,
}

#[repr(C)]
struct Record {
    kind: u8,
    endpoints: [u8; 2],
    padding: [u8; 5],
    colors: [usize; 6],
}

const _: () = {
    assert!(std::mem::offset_of!(LocalColor, bytes) == COLOR);
    assert!(std::mem::offset_of!(Record, endpoints) == 1);
    assert!(std::mem::offset_of!(Record, colors) == SOURCES);
    assert!(size_of::<Record>() == RECORD_SIZE);
};

/// Keep both allocations until every draw and wrap view has finished.
/// Moving the table leaves their addresses unchanged. Rebuilding it does not.
#[derive(Default)]
pub(super) struct Table {
    palette: Vec<LocalColor>,
    records: Vec<Record>,
}

impl Table {
    pub(super) fn rebuild(&mut self, snapshot: &Segments) {
        self.records.clear();
        self.palette.clear();
        self.palette.extend(snapshot.palette.iter().map(|&bytes| LocalColor { prefix: [0; COLOR], bytes }));
        // Derive pointers only after the palette has stopped growing.
        let palette = &self.palette;
        self.records.extend(snapshot.entries.iter().zip(&snapshot.styles).map(|(segment, style)| {
            let colors = if uses_colors(segment.kind) { style.palette.map(|index| &palette[index as usize] as *const LocalColor as usize) } else { [0; 6] };
            Record { kind: segment.kind, endpoints: style.endpoints, padding: [0; 5], colors }
        }));
    }

    pub(super) fn records(&self) -> usize {
        if self.records.is_empty() {
            0
        } else {
            self.records.as_ptr() as usize
        }
    }

    #[cfg(any(test, feature = "dev"))]
    pub(super) fn matches_snapshot(&self, snapshot: &Segments) -> bool {
        self.records.len() == snapshot.entries.len()
            && self.palette.len() == snapshot.palette.len()
            && self.palette.iter().zip(&snapshot.palette).all(|(local, color)| local.bytes == *color)
            && self.records.iter().enumerate().all(|(i, record)| {
                let style = &snapshot.styles[i];
                record.kind == snapshot.entries[i].kind
                    && record.endpoints == style.endpoints
                    && (!uses_colors(record.kind) || record.colors == style.palette.map(|id| &self.palette[id as usize] as *const LocalColor as usize))
            })
    }

    /// Compare the actual draw inputs while the original layer and country
    /// objects are still protected and before redirecting the native record base.
    #[cfg(any(test, feature = "dev"))]
    pub(super) fn matches(&self, m: &Memory, snapshot: &Segments, border: usize) -> bool {
        let Ok(live) = Vector::<RECORD_SIZE>::read(m, border, RECORDS) else { return false };
        if live.count != self.records.len() || !self.matches_snapshot(snapshot) {
            return false;
        }
        let mut rows = [[0; RECORD_SIZE]; BATCH];
        for first in (0..live.count).step_by(BATCH) {
            let count = BATCH.min(live.count - first);
            if live.batch(m, first, &mut rows[..count]).is_err() {
                return false;
            }
            for (i, row) in rows[..count].iter().enumerate() {
                let index = first + i;
                let record = &self.records[index];
                if record.kind != row[0] || record.endpoints != row[1..3] {
                    return false;
                }
                if uses_colors(record.kind) {
                    for (slot, source) in sources(row).into_iter().enumerate() {
                        let id = snapshot.styles[index].palette[slot] as usize;
                        let local = &self.palette[id];
                        if color(m, source) != Ok(local.bytes) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vector<T>(layer: &mut [u8], at: usize, elements: &[T]) {
        let range = elements.as_ptr_range();
        layer[at..at + 8].copy_from_slice(&(range.start as usize).to_le_bytes());
        layer[at + 8..at + 16].copy_from_slice(&(range.end as usize).to_le_bytes());
    }

    fn row(kind: u8, colors: [usize; 6]) -> [u8; RECORD_SIZE] {
        let mut bytes = [0; RECORD_SIZE];
        bytes[..3].copy_from_slice(&[kind, 2, 5]);
        for (dst, address) in bytes[SOURCES..].chunks_exact_mut(8).zip(colors) {
            dst.copy_from_slice(&address.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn exclusive_layers_can_be_reused_after_drawing() {
        use super::super::{enter, reset, snapshot::MapLayersSnapshot};
        use std::sync::Arc;

        let mut frame = Arc::<MapLayersSnapshot>::default();
        drop(enter(frame.clone(), 1, false, 0));
        assert!(Arc::get_mut(&mut frame).is_some());
        reset();
    }

    #[test]
    fn first_draw_builds_once_per_publication_and_reset_keeps_active_records_alive() {
        use super::super::{enter, reset, snapshot::MapLayersSnapshot, RENDERER};
        use std::sync::Arc;

        let mut frame = MapLayersSnapshot::default();
        frame.borders.gui_marks = true;
        let segments = &mut frame.borders.segments;
        segments.entries.push(Segment { left: 1, right: 2, kind: 4, mode_flag: 0 });
        segments.styles.push(Style { endpoints: [2, 5], palette: [0; 6] });
        segments.palette.push([17; 16]);
        let frame = Arc::new(frame);
        {
            let _draw = enter(frame.clone(), 1, false, 0);
            RENDERER.with_borrow_mut(|r| {
                assert!(r.table.matches_snapshot(&frame.borders.segments));
                // Rebuilding would clear the padding even if it reused the allocation.
                r.table.records[0].padding[0] = 1;
            });
        }
        {
            let _draw = enter(frame.clone(), 1, true, 0);
            RENDERER.with_borrow(|r| assert_eq!(r.table.records[0].padding[0], 1));
        }
        let mut replacement = Arc::into_inner(frame).unwrap();
        replacement.borders.segments.palette[0] = [23; 16];
        let frame = Arc::new(replacement);
        {
            let _draw = enter(frame.clone(), 1, true, 0);
            reset();
            RENDERER.with_borrow(|r| assert!(r.table.matches_snapshot(&frame.borders.segments)));
        }
        RENDERER.with_borrow(|r| assert_eq!(r.table.records(), 0));
    }

    #[test]
    fn palette_preserves_all_six_slots_aliases_and_independent_equal_colors() {
        let m = Memory { base: 0 };
        let mut live: [[u8; 32]; 6] = std::array::from_fn(|i| std::array::from_fn(|j| (i * 32 + j) as u8));
        live[5] = live[0];
        let addresses: [usize; 6] = std::array::from_fn(|i| live[i].as_ptr() as usize);
        let rows = [row(4, addresses), row(5, [addresses[2]; 6]), row(7, [addresses[5]; 6])];
        let edges = [[0u8; EDGE_SIZE]; 3];
        let mut layer = [0; RECORDS + 16];
        vector(&mut layer, RECORDS, &rows);
        vector(&mut layer, GEOMETRY, &edges);
        let border = layer.as_ptr() as usize;
        let mut snapshot = Segments::default();
        snapshot.capture(&m, border, 0).unwrap();
        assert_eq!(snapshot.palette.len(), 6);
        let mut table = Table::default();
        table.rebuild(&snapshot);
        assert!(table.matches(&m, &snapshot, border));

        // Follow the exact pointer chain of the native draw, including the
        // final component. Equal bytes on two countries retain distinct slots.
        let base = table.records();
        let mut first = [0; RECORD_SIZE];
        m.read_into(base, &mut first).unwrap();
        assert_eq!(&first[..3], &[4, 2, 5]);
        let local = sources(&first);
        assert_ne!(local[0], local[5]);
        for (i, &pointer) in local.iter().enumerate() {
            assert!(!addresses.contains(&pointer));
            assert_eq!(color(&m, pointer).unwrap(), live[i][COLOR..]);
            live[i][31] ^= 0x80;
            assert!(!table.matches(&m, &snapshot, border));
            live[i][31] ^= 0x80;
        }
        for slot in 0..6 {
            assert_eq!(m.ptr(base + RECORD_SIZE + SOURCES + slot * 8).unwrap(), local[2]);
            assert_eq!(m.ptr(base + 2 * RECORD_SIZE + SOURCES + slot * 8).unwrap(), local[5]);
        }

        // A subsequent capture observes the changed bytes with the very same
        // source pointers. The previous draw owns its data until the next rebuild.
        let old = color(&m, local[5]).unwrap();
        live[5][COLOR..].fill(0xff);
        snapshot.capture(&m, border, 0).unwrap();
        assert!(!table.matches(&m, &snapshot, border));
        assert_eq!(color(&m, local[5]).unwrap(), old);
        table.rebuild(&snapshot);
        assert!(table.matches(&m, &snapshot, border));
        assert_eq!(table.records(), base);
        assert_eq!(color(&m, m.ptr(base + SOURCES + 5 * 8).unwrap()).unwrap(), [0xff; 16]);
        drop(snapshot);
        assert_eq!(color(&m, m.ptr(base + SOURCES).unwrap()).unwrap(), old);
    }

    #[test]
    fn geometry_and_mode_flags_keep_their_indices_across_batches() {
        let m = Memory { base: 0 };
        let mut edges = [[0u8; EDGE_SIZE]; BATCH + 1];
        edges[BATCH][..4].copy_from_slice(&[0x34, 0x82, 0x78, 0x56]);
        let mut flags = [0u8; BATCH + 1];
        flags[BATCH] = 1;
        let rows: [_; BATCH + 1] = std::array::from_fn(|i| row([0, 1, 2, 3, 6, 8][i % 6], [usize::MAX; 6]));
        let mut layer = [0; RECORDS + 16];
        vector(&mut layer, RECORDS, &rows);
        vector(&mut layer, GEOMETRY, &edges);
        vector(&mut layer, MODE_FLAGS, &flags);
        let border = layer.as_ptr() as usize;
        let mut snapshot = Segments::default();
        let mut table = Table::default();
        snapshot.capture(&m, border, 0x1a).unwrap();
        let segment = snapshot.segments()[BATCH];
        assert_eq!(segment.left, 0x8234);
        assert_eq!(segment.right, 0x5678);
        assert_eq!(segment.kind, rows[BATCH][0]);
        assert_eq!(segment.mode_flag, 1);
        table.rebuild(&snapshot);
        assert!(table.palette.is_empty());
        assert!(table.records.iter().all(|record| record.colors == [0; 6]));
        assert!(table.matches(&m, &snapshot, border));

        vector(&mut layer, MODE_FLAGS, &flags[..BATCH]);
        snapshot.capture(&m, border, 0).unwrap();
        assert_eq!(snapshot.segments()[BATCH].mode_flag, 0);
        assert!(snapshot.capture(&m, border, 0x1a).is_err());
        assert!(snapshot.segments().is_empty());
    }

    #[test]
    fn malformed_records_discard_partial_captures() {
        let m = Memory { base: 0 };
        let mut layer = [0; RECORDS + 16];
        let border = layer.as_ptr() as usize;
        let mut snapshot = Segments::default();
        let mut table = Table::default();
        snapshot.capture(&m, border, 0).unwrap();
        assert!(table.matches(&m, &snapshot, border));
        let edges = [[0u8; EDGE_SIZE]; 2];
        let live = [0x80u8; 32];
        let address = live.as_ptr() as usize;
        vector(&mut layer, GEOMETRY, &edges);
        assert!(snapshot.capture(&m, border, 0).is_err());
        for invalid in [row(4, [0; 6]), row(7, [usize::MAX; 6]), row(9, [address; 6])] {
            let rows = [row(4, [address; 6]), invalid];
            vector(&mut layer, RECORDS, &rows);
            assert!(snapshot.capture(&m, border, 0).is_err());
            assert!(snapshot.segments().is_empty());
            assert!(snapshot.palette.is_empty());
            table.rebuild(&snapshot);
            assert_eq!(table.records(), 0);
            assert!(!table.matches(&m, &snapshot, border));
        }
        layer[RECORDS..RECORDS + 8].copy_from_slice(&1usize.to_le_bytes());
        for end in [0, RECORD_SIZE, 1 + RECORD_SIZE * (usize::from(u16::MAX) + 2)] {
            layer[RECORDS + 8..RECORDS + 16].copy_from_slice(&end.to_le_bytes());
            assert!(Vector::<RECORD_SIZE>::read(&m, border, RECORDS).is_err());
        }
    }
}
