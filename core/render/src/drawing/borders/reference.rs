//! Sample the native classifier under exclusive world ownership. The camera
//! loop runs once for the comparison. Both classifiers see its exact output.
//! This does not run a second draw, advance the clock or submit any commands.
use super::{classify, segments, visible_segments, Lists, Snapshot, Visible, COUNTS, LISTS, PREPARE, VECTOR_SIZE};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::InGameIdler;
use eu4_harmony_core_native::points::GameFunction;
use std::cell::RefCell;

#[derive(Default)]
struct Sample {
    frames: u64,
    last: Option<(u64, i32, u32)>,
    active: bool,
    captured: Option<Result<()>>,
    visible: Vec<Visible>,
    lists: Lists,
    table: segments::Table,
}

thread_local! {
    static SAMPLE: RefCell<Sample> = RefCell::new(Sample::default());
}

pub(super) fn observe(address: usize, count: u32) {
    SAMPLE.with_borrow_mut(|s| {
        if s.active {
            s.captured = Some(visible_segments(&mut s.visible, address, count));
        }
    });
}

pub(super) fn reset() {
    SAMPLE.with_borrow_mut(|s| *s = Sample::default());
}

pub(super) fn verify(m: &Memory, snapshot: &Snapshot, idler: usize, layer: usize) -> Result<bool> {
    let inputs = snapshot.inputs();
    let key = (snapshot.geometry.unwrap(), inputs.map_mode, inputs.selected);
    let due = SAMPLE.with_borrow_mut(|s| {
        s.frames += 1;
        if s.last == Some(key) && !s.frames.is_multiple_of(120) {
            return false;
        }
        s.captured = None;
        s.active = true;
        true
    });
    if !due {
        return Ok(false);
    }
    let result = m.ptr(idler + InGameIdler::CAMERA).and_then(|camera| {
        if camera == 0 {
            return Err("missing camera during border comparison".into());
        }
        GameFunction::<2>::at(PREPARE).call(m, [layer, camera])
    });
    SAMPLE.with_borrow_mut(|s| {
        s.active = false;
        result?;
        s.captured.take().ok_or("native classifier did not run")??;
        if !classify::classify(&inputs, &s.visible, &mut s.lists) {
            return Err("native border camera output outside snapshot".into());
        }
        check_lists(m, layer, &s.lists)?;
        s.table.rebuild(&snapshot.segments);
        if !s.table.matches(m, &snapshot.segments, layer) {
            return Err("border segment colors differ from the native records".into());
        }
        let views = s.visible.iter().fold(0, |mask, item| mask | item.views);
        log!(
            "drawing: border lists and colors match, frame {}, mode {}, selected {}, {} visible of {}, views {views:#x}",
            s.frames,
            inputs.map_mode,
            inputs.selected,
            s.visible.len(),
            inputs.segments.len()
        );
        s.last = Some(key);
        Ok(true)
    })
}

pub(super) fn check_lists(m: &Memory, layer: usize, lists: &Lists) -> Result<()> {
    let counts = m.ptr(layer + COUNTS)?;
    let vectors = m.ptr(layer + LISTS)?;
    for (kind, entries) in lists.0.iter().enumerate() {
        let count = m.u32(counts + kind * 4)? as usize;
        if count != entries.len() {
            return Err(format!("border list {kind}: native {count}, snapshot {}", entries.len()));
        }
        let start = m.ptr(vectors + kind * VECTOR_SIZE)?;
        for (i, item) in entries.iter().enumerate() {
            let [lo, hi] = item.segment.to_le_bytes();
            let native = m.u32(start + i * 4)?.to_le_bytes();
            if native != [lo, hi, item.color, item.views] {
                return Err(format!("border list {kind} item {i}: native {native:?}, snapshot {item:?}"));
            }
        }
    }
    Ok(())
}
