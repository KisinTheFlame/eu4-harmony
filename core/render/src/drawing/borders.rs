//! Prepared province borders. Retain native list allocation, camera culling,
//! mesh submission and fade timing. Only classification and its color sources
//! change ownership. Inline draws still run the original pass with exclusive world access.
mod capture;
mod classify;
mod segments;

use super::{interaction, is_prepared_draw, snapshot};
pub(super) use capture::{clear_temporary_marks, Snapshot};
use classify::{Lists, Visible};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::campaign::globals::{MAP, WORLD};
use eu4_harmony_core_native::objects::{Map, World};
use eu4_harmony_core_native::points::Point;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

const RECORDS: usize = 0xc8;
const LISTS: usize = 0xe0;
const COUNTS: usize = 0xf8;
const VECTOR_SIZE: usize = 0x18;
const LAZY: usize = 0x12dd5c8;
const LAZY_TEST: usize = 0x12dd5d4;
const CULL: usize = 0x12dd5e5;
const PROJECT: usize = 0x12dda61;
const SCAN: usize = 0x12dda6f;
const DONE: usize = 0x12ddd20;
const DRAW_LISTS: usize = 0x12de074;
const DRAW_NEXT: usize = 0x12de07b;
const DRAW_END: usize = 0x12de545;
const FREE_GEOMETRY: usize = 0x12dcf40;
const PREPARE: usize = 0x12dd3b0;

static GEOMETRY_EPOCH: AtomicU64 = AtomicU64::new(1);

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::replace_hook(FREE_GEOMETRY, "48 89 5c 24 08 48 89 6c 24 10", "border geometry released", &RELEASE),
        Point::keep(PREPARE, "41 54 41 55 48 83 ec 38", "prepare native province border lists"),
        Point::keep(0x12dd429, "4c 8d b9 e0 00 00 00 45 33 f6 49 8b 5f 08 4d 8b 0f", "border list storage").uses(&[LISTS]),
        Point::keep(0x12dd557, "49 83 c6 18 49 81 fe d8 00 00 00", "border list vector stride").uses(&[VECTOR_SIZE, VECTOR_SIZE * 9]),
        Point::keep(0x12dd567, "49 8d 9d f8 00 00 00 ba 09 00 00 00", "border list counts").uses(&[COUNTS, 9]),
        Point::mid_hook(LAZY, "49 8b 85 d0 00 00 00 4c 8b 74 24 28", "prepared border records already rebuilt", &SKIP_LAZY).uses(&[RECORDS + 8, 0x28]),
        Point::keep(LAZY_TEST, "49 3b 85 c8 00 00 00 75 08 49 8b cd e8 db fa ff ff", "empty record table triggers border rebuild").uses(&[RECORDS]),
        Point::keep(CULL, "4c 8b 0b 4d 8b c7 49 8b d4 49 8b cd e8 1a 00 00 00", "border camera culling called"),
        Point::keep(0x12dd7c0, "4c 8b 95 c0 00 00 00 45 33 c0", "border layer after camera scratch allocation"),
        Point::keep(0x12dd9f1, "49 8b c1 41 ff c7 48 ff c7 49 83 c1 08 89 10 44 88 60 04", "visible segment number, count and view mask").uses(&[8, 4]),
        Point::keep(0x12dda5d, "4c 8b 65 20", "border camera results in r12"),
        Point::mid_hook(PROJECT, "48 8b 05 70 24 06 01 48 8b 1d 09 24 06 01", "classify visible borders from the frame", &CLASSIFY).uses(&[MAP, WORLD]),
        Point::keep(SCAN, "4c 8b 9b 00 1e 00 00 45 89 83 08 03 00 00 4c 8b 88 f8 06 00 00 48 8b 90 f0 06 00 00", "native border selection scan").uses(&[
            World::MAP_MANAGER,
            Map::PROVINCES,
            Map::PROVINCES + 8,
        ]),
        Point::keep(0x12ddca5, "48 8b bd d8 00 00 00 48 8b 85 c0 00 00 00", "border classifier layer argument").uses(&[0xc0]),
        Point::keep(DONE, "0f 28 75 60 0f 28 7d 50 44 0f 28 45 40 48 8d 65 78", "border classification returns"),
        Point::keep(
            0x12de00d,
            "f2 0f 10 8f 18 01 00 00 66 0f 2f ce 76 19 48 b8 00 00 00 00 00 00 59 c0 48 89 87 18 01 00 00",
            "native border fade and clock rewind",
        ),
        Point::mid_hook(DRAW_LISTS, "4c 63 bd 18 01 00 00", "draw borders with the frame's colors", &DRAW).uses(&[0x118]),
        Point::keep(DRAW_NEXT, "4c 89 7c 24 60 48 63 85 20 01 00 00 4c 3b f8 0f 8d b5 04 00 00", "first border list for the view"),
        Point::keep(DRAW_END, "48 8b 47 08 48 8b 90 98 00 00 00 48 8b ce ff 15 ef 2d cf 00", "restore render state after the border lists"),
        Point::keep(0x12de090, "48 8b 85 10 01 00 00 48 8b 00 4a 63 14 b8 4b 8d 0c 7f 48 8b 03 4c 8b 34 c8 4d 8d 24 96", "draw counted border list prefixes"),
    ];
    points.extend(capture::points());
    points.extend(segments::points());
    points
}

replace_hook! {
    RELEASE(_ctx) => {
        GEOMETRY_EPOCH.fetch_add(1, Ordering::AcqRel);
        Replace::Original
    }
}

// After the fade write the remaining draw only reads renderer resources
// through +0x80 and the color records through +0xc8. Redirect the register,
// never the game's object. The render thread owns this view across all calls.
#[repr(C, align(16))]
struct DrawLayer {
    resources: [u8; RECORDS],
    records: usize,
}

const _: () = assert!(std::mem::offset_of!(DrawLayer, records) == RECORDS);

#[derive(Default)]
struct Renderer {
    frame: Option<Arc<snapshot::MapLayersSnapshot>>,
    palette_source: Weak<snapshot::MapLayersSnapshot>,
    sequence: Option<u64>,
    idler: usize,
    marks: capture::Marks,
    table: segments::Table,
    visible: Vec<Visible>,
    lists: Lists,
    view: Option<Box<DrawLayer>>,
    classified: bool,
    reset_on_exit: bool,
    #[cfg(feature = "dev")]
    verified: bool,
    #[cfg(feature = "dev")]
    gui_frame: bool,
    #[cfg(feature = "dev")]
    draws: [u64; 2],
}

// Only the main thread enters a prepared draw. No worker touches this storage.
thread_local! {
    static RENDERER: RefCell<Renderer> = RefCell::new(Renderer::default());
}

pub(super) struct DrawScope;

pub(super) fn enter(frame: Arc<snapshot::MapLayersSnapshot>, sequence: u64, _gui_frame: bool, idler: usize) -> DrawScope {
    RENDERER.with_borrow_mut(|r| {
        #[cfg(feature = "dev")]
        {
            r.gui_frame = _gui_frame;
        }
        // A display turn can adopt new map layers without replacing the scene.
        let changed = if frame.borders.gui_marks { r.palette_source.as_ptr() != Arc::as_ptr(&frame) } else { r.sequence != Some(sequence) };
        if changed {
            #[cfg(feature = "dev")]
            {
                r.verified = false;
            }
            // Only the sealed capture reaches this point. Keep its color
            // pointers stable across wrap views and every GUI redraw.
            r.table.rebuild(&frame.borders.segments);
            // Exclusive preparation reuses its storage through Arc::get_mut.
            r.palette_source = if frame.borders.gui_marks { Arc::downgrade(&frame) } else { Weak::new() };
            r.sequence = (!frame.borders.gui_marks).then_some(sequence);
        }
        r.frame = Some(frame);
        r.idler = idler;
        r.classified = false;
    });
    DrawScope
}

impl Drop for DrawScope {
    fn drop(&mut self) {
        RENDERER.with_borrow_mut(|r| {
            if r.reset_on_exit {
                *r = Renderer::default();
            } else {
                r.frame = None;
                r.idler = 0;
                r.classified = false;
            }
        });
    }
}

pub(super) fn reset() {
    RENDERER.with_borrow_mut(|r| {
        // A reentrant reset must not free the table or redirected layer
        // while a native view still holds either address.
        if r.frame.is_some() {
            r.reset_on_exit = true;
            r.classified = false;
        } else {
            *r = Renderer::default();
        }
    });
    #[cfg(feature = "dev")]
    reference::reset();
}

mid_hook! {
    SKIP_LAZY(ctx) -> Test = LAZY_TEST, Cull = CULL => {
        // Restore the caller's r14 on both exits.
        ctx.r14 = unsafe { *(ctx.stack_addr(0x28) as *const usize) };
        if is_prepared_draw() {
            return Exit::Cull;
        }
        ctx.rax = unsafe { *((ctx.r13 + RECORDS + 8) as *const usize) };
        Exit::Test
    }
}

/// Native culling scratch lives only until the classifier returns. Its last
/// three bytes per entry are padding and need not have been initialized.
fn visible_segments(out: &mut Vec<Visible>, address: usize, count: u32) -> Result<()> {
    out.clear();
    if count > u32::from(u16::MAX) + 1 || (count != 0 && address == 0) {
        return Err("invalid visible border count".into());
    }
    out.reserve(count as usize);
    for i in 0..count as usize {
        let at = address + i * 8;
        // SAFETY: the checked culling loop emitted exactly r15d entries at
        // r12. Its alloca starts four bytes after the stack sentinel.
        let segment = unsafe { (at as *const u32).read_unaligned() };
        let views = unsafe { *((at + 4) as *const u8) };
        out.push(Visible { segment: segment.try_into().map_err(|_| "invalid visible border index")?, views });
    }
    Ok(())
}

fn submit(m: &Memory, layer: usize, lists: &Lists) -> Result<()> {
    let vectors = m.ptr(layer + LISTS)?;
    let counts = m.ptr(layer + COUNTS)?;
    let mut sizes = [0u8; 9 * 4];
    for (i, list) in lists.0.iter().enumerate() {
        if list.is_empty() {
            continue;
        }
        let vector = vectors + i * VECTOR_SIZE;
        let start = m.ptr(vector)?;
        let size = std::mem::size_of_val(list.as_slice());
        if start == 0 || m.ptr(vector + 8)?.checked_sub(start).is_none_or(|space| space < size) {
            return Err("native border list too small".into());
        }
        // SAFETY: Entry is a padding-free four-byte native list item.
        let bytes = unsafe { std::slice::from_raw_parts(list.as_ptr().cast::<u8>(), size) };
        m.write_in_process(start, bytes)?;
        sizes[i * 4..][..4].copy_from_slice(&(list.len() as u32).to_le_bytes());
    }
    // The caller zeroed every count. Publish all nine only after every copy.
    m.write_in_process(counts, &sizes)
}

impl Renderer {
    fn classify(&mut self, m: &Memory, layer: usize, visible: usize, count: u32) -> Result<()> {
        self.classified = false;
        if self.reset_on_exit {
            return Ok(());
        }
        let frame = self.frame.as_ref().ok_or("no world snapshot")?;
        let snapshot = &frame.borders;
        if snapshot.geometry != Some(GEOMETRY_EPOCH.load(Ordering::Acquire)) {
            return Err("border geometry changed after capture".into());
        }
        visible_segments(&mut self.visible, visible, count)?;
        let inputs =
            if snapshot.gui_marks { self.marks.for_draw(m, self.idler, layer, snapshot, interaction::selected_province())? } else { snapshot.inputs() };
        if !classify::classify(&inputs, &self.visible, &mut self.lists) {
            return Err("visible borders outside captured inputs".into());
        }
        let view = self.view.get_or_insert_with(|| Box::new(DrawLayer { resources: [0; RECORDS], records: 0 }));
        m.read_into(layer, &mut view.resources[..0x88])?;
        view.records = self.table.records();
        submit(m, layer, &self.lists)?;
        #[cfg(feature = "dev")]
        if snapshot.sampled && !self.verified {
            reference::check_lists(m, layer, &self.lists)?;
            if !self.table.matches_snapshot(&snapshot.segments) {
                return Err("draw palette differs from captured colors".into());
            }
            self.verified = true;
            let views = self.visible.iter().fold(0, |mask, item| mask | item.views);
            log!("drawing: verified submitted border lists and palette, {} visible segments, views {views:#x}", self.visible.len());
        }
        self.classified = true;
        Ok(())
    }
}

mid_hook! {
    CLASSIFY(ctx) -> Native = SCAN, Classified = DONE => {
        let m = eu4_harmony_core_native::hooked_memory();
        if is_prepared_draw() {
            let layer = unsafe { *((ctx.rbp + 0xc0) as *const usize) };
            RENDERER.with_borrow_mut(|r| {
                if let Err(e) = r.classify(&m, layer, ctx.r12, ctx.r15 as u32) {
                    super::staged::invalidate();
                    log!("drawing: invalidated border frame: {e}");
                }
            });
            return Exit::Classified;
        }
        #[cfg(feature = "dev")]
        reference::observe(ctx.r12, ctx.r15 as u32);
        #[cfg(feature = "dev")]
        super::display_test::world_access("native border classifier");
        ctx.rax = unsafe { *(m.at(MAP) as *const usize) };
        ctx.rbx = unsafe { *(m.at(WORLD) as *const usize) };
        Exit::Native
    }
}

mid_hook! {
    DRAW(ctx) -> Draw = DRAW_NEXT, End = DRAW_END => {
        ctx.r15 = unsafe { *((ctx.rbp + 0x118) as *const i32) } as isize as usize;
        if is_prepared_draw() {
            return RENDERER.with_borrow_mut(|r| {
                if let Some(view) = r.view.as_ref().filter(|_| r.classified) {
                    ctx.rdi = &**view as *const DrawLayer as usize;
                    #[cfg(feature = "dev")]
                    {
                        let index = usize::from(r.gui_frame);
                        r.draws[index] += 1;
                        if r.draws[index] == 1 || r.draws[index].is_multiple_of(2048) {
                            log!("drawing: border passes with published colors: {} native, {} GUI", r.draws[0], r.draws[1]);
                        }
                    }
                    Exit::Draw
                } else {
                    // The native empty-range exit restores render state and
                    // destroys the counts copy without reading a partial list.
                    Exit::End
                }
            });
        }
        Exit::Draw
    }
}

#[cfg(feature = "dev")]
mod reference;

#[cfg(test)]
mod tests {
    use super::*;
    use classify::Entry;

    #[test]
    fn culling_scratch_keeps_first_view_masks_and_discards_padding() {
        let scratch = [3u8, 0, 0, 0, 4, 0xfa, 0xfb, 0xfc, 1, 0, 0, 0, 2, 0xff, 0xff, 0xff];
        let mut visible = Vec::new();
        visible_segments(&mut visible, scratch.as_ptr() as usize, 2).unwrap();
        assert_eq!(visible.len(), 2);
        assert_eq!(visible[0].segment, 3);
        assert_eq!(visible[0].views, 4);
        assert_eq!(visible[1].segment, 1);
        assert_eq!(visible[1].views, 2);
        assert!(visible_segments(&mut visible, 0, 1).is_err());
        assert!(visible_segments(&mut visible, 0, 0).is_ok());
        assert!(visible.is_empty());
    }

    #[test]
    fn counts_publish_only_when_all_native_list_prefixes_fit() {
        let m = Memory { base: 0 };
        let mut layer = [0usize; 34];
        let mut vectors = [[0usize; 3]; 9];
        let mut counts = [0u32; 9];
        let mut output = [[0u8; 8]; 9];
        for (header, list) in vectors.iter_mut().zip(&mut output) {
            let at = list.as_mut_ptr() as usize;
            *header = [at, at + list.len(), at + list.len()];
        }
        layer[COUNTS / 8] = counts.as_mut_ptr() as usize;
        layer[LISTS / 8] = vectors.as_ptr() as usize;
        let mut lists = Lists::default();
        for (i, list) in lists.0.iter_mut().enumerate() {
            list.push(Entry { segment: 0x1ff, color: i as u8, views: 2 });
        }
        lists.0[8].extend([Entry::default(); 2]);
        assert!(submit(&m, layer.as_ptr() as usize, &lists).is_err());
        assert_eq!(counts, [0; 9]);
        lists.0[8].pop();
        submit(&m, layer.as_ptr() as usize, &lists).unwrap();
        assert_eq!(counts, [1, 1, 1, 1, 1, 1, 1, 1, 2]);
        assert_eq!(output[8], [0xff, 1, 8, 2, 0, 0, 0, 0]);
        submit(&m, layer.as_ptr() as usize, &Lists::default()).unwrap();
        assert_eq!(counts, [0; 9]);
    }
}
