//! Development checks compare one completed native submission with its
//! draw-ready representation. Never rerun marker or entity updates.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub(super) const CAMERA: usize = 0x20;

pub(super) fn check(m: &Memory, map: usize, b: &Resident, elapsed: Duration) -> Result<()> {
    let lists = [MESH_OPAQUE_LISTS, MESH_TRANSPARENT_LISTS, SHADOW].map(|rva| m.at(rva));
    let mut projected = Projected::default();
    // Only compare records the native marker pass could have submitted.
    projected.select(b, &projection::views(m, m.ptr(map + CAMERA)?)?, &[])?;
    let mut first = None;
    let mut differences = 0;
    static FRAMES: AtomicUsize = AtomicUsize::new(0);
    let number = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    let mut items = Vec::new();
    let mut rings = [0usize; 2];
    let mut parts = 0;
    let mut inspected = vec![false; b.objects.len()];
    for (pass, base) in lists.into_iter().enumerate() {
        let mut views = [Span::default(); MESH_VIEW_COUNT];
        unsafe {
            read(m, base, &mut views)?;
        }
        for (view, source) in views.into_iter().enumerate() {
            let target = &projected.draws[pass][view];
            let n = source.count::<Draw>(eu4_harmony_core_native::containers::MOST)?;
            items.resize(n, Draw::default());
            unsafe {
                read(m, source.start, &mut items)?;
            }
            // The native pass also sees off-screen producers. A difference
            // in view selection should leave the candidate frame available
            // for inspection. A corrupt resource binding still rejects it.
            for i in 0..n.max(target.len()) {
                let entry = items.get(i);
                let slot = entry.and_then(|entry| b.instances.get(&entry.object)).copied();
                if !matches!((entry,slot,target.get(i)),(Some(source),Some(slot),Some(local))
                    if local.level==source.level && local.transform==source.transform && local.object==std::ptr::from_ref(&b.objects[slot]) as usize)
                {
                    first.get_or_insert((pass, view, i, n, target.len()));
                    differences += 1;
                }
                let (Some(entry), Some(slot)) = (entry, slot) else { continue };
                let object = &b.objects[slot];
                if std::mem::replace(&mut inspected[slot], true) {
                    continue;
                }
                let native = Object::read(m, entry.object)?;
                if native.kind != object.kind
                    || native.animation != object.animation
                    || native.textures != object.textures
                    || native.sampler != object.sampler
                    || native.translucent != object.translucent
                    || native.levels.count::<Span>(eu4_harmony_core_native::containers::MOST)?
                        != object.levels.count::<Span>(eu4_harmony_core_native::containers::MOST)?
                    || (native.constants != 0) != (object.constants != 0)
                    || (native.constants != 0 && native.size != object.size)
                {
                    return Err("mesh bindings differ from native".into());
                }
                if object.size != 0 {
                    check_bytes(m, native.constants, object.constants, object.size as usize)?;
                }
                for level in 0..b.values.placements[slot].levels.len() {
                    let mut span = Span::default();
                    unsafe {
                        read(m, native.levels.start + level * size_of::<Span>(), std::slice::from_mut(&mut span))?;
                    }
                    let bound = unsafe { *(object.levels.start as *const Span).add(level) };
                    let size = bound.end - bound.start;
                    if span.end.checked_sub(span.start) != Some(size) {
                        return Err("material count differs from native".into());
                    }
                    if size != 0 {
                        check_bytes(m, span.start, bound.start, size)?;
                    }
                    parts += size / MATERIAL_SIZE;
                }
                match eu4_harmony_core_native::game_string::key(m, native.kind + TYPE_NAME).as_deref() {
                    Ok("selection") => rings[0] += 1,
                    Ok("selection_navy") => rings[1] += 1,
                    _ => {}
                }
            }
        }
    }
    static LAST: AtomicUsize = AtomicUsize::new(0);
    let key = (rings[0] << 32) | rings[1];
    if LAST.swap(key, Ordering::Relaxed) != key || number.is_power_of_two() {
        let counts = projected.draws.each_ref().map(|views| views.each_ref().map(Vec::len));
        let bytes = b.bytes();
        log!(
            "drawing: mesh projection frame {number}, by pass and view {counts:?}, native differences={differences}, first (pass, view, index, native, projected)={first:?}, placements={}, animated={}, materials={parts}, selection={rings:?}, binding and values={bytes} bytes, capture={} us",
            b.objects.len(),
            b.animation_count(),
            elapsed.as_micros()
        );
    }
    Ok(())
}

fn check_bytes(m: &Memory, mut source: usize, mut bound: usize, mut size: usize) -> Result<()> {
    let mut scratch = [0u8; 256];
    while size > 0 {
        let n = size.min(scratch.len());
        m.read_into(source, &mut scratch[..n])?;
        if &scratch[..n] != unsafe { std::slice::from_raw_parts(bound as *const u8, n) } {
            return Err("mesh shader bytes differ from native".into());
        }
        source += n;
        bound += n;
        size -= n;
    }
    Ok(())
}

pub(super) fn draw(lists: Lists, pass: usize, view: usize) {
    static COUNTS: [AtomicUsize; 18] = [const { AtomicUsize::new(0) }; 18];
    let list = unsafe { *(lists.bases[pass] as *const Span).add(view) };
    let count = (list.end - list.start) / MESH_DRAW_ITEM_SIZE;
    if count == 0 {
        return;
    }
    let index = usize::from(lists.is_display) * 9 + pass * 3 + view;
    let n = COUNTS[index].fetch_add(1, Ordering::Relaxed) + 1;
    if n.is_power_of_two() {
        let mode = if lists.is_display { "GUI" } else { "native" };
        log!("drawing: {mode} mesh pass {pass} view {view}, {count} draws, occurrence {n}");
    }
}
