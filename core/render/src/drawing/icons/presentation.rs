//! The native depth list is still in placement order here, but all holders
//! have finished filling or suppressing their controls. Select the current
//! camera's windows now and use the same selection on subsequent draws.
use super::{
    batch::{Batch, Slot, Window},
    projection::Camera,
    state, Snapshot,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{
        gui::{classes, functions::SET_POSITION},
        GuiWindow,
    },
    points::{GameFunction, Point},
};

use std::collections::HashSet;

const LIST: usize = 0x650;
const COUNT: usize = 0x65c;
const SHOW: usize = 0x40;
const HIDE: usize = 0x48;
const PREPEND: usize = 0x108;
const SORT: GameFunction<4> = GameFunction::at(0x10b06e0);
const STRIDE: usize = 0x10;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x10a6e35, "48 63 85 5c 06 00 00", "select filled map windows before the native depth sort", &SELECT).uses(&[COUNT]),
        Point::keep(
            0x10a6e3c,
            "85 c0 74 65 48 8b 8d 50 06 00 00 48 8b d0 48 c1 e2 04 4c 8b c0 48 03 d1 45 33 c9 e8 84 98 00 00",
            "sort the selected map windows by depth",
        )
        .uses(&[LIST]),
        Point::keep(
            0x10a6e70,
            "48 8b 85 50 06 00 00 48 8b 0c 06 80 b9 f4 00 00 00 00 75 17 80 b9 f5 00 00 00 00 74 0e 48 8b 41 30 48 83 c1 30 ff 90 08 01 00 00",
            "prepend only live open windows to the scene",
        )
        .uses(&[LIST, GuiWindow::DEAD, GuiWindow::OPEN, GuiWindow::GUI, PREPEND]),
        Point::keep(0x10a6e9b, "48 83 c6 10 48 83 eb 01 75 cb", "map window depth record size").uses(&[STRIDE]),
        Point::keep(0x10a6ea5, "48 8b 5c 24 48 48 8b 6c 24 50 48 83 c4 30 5e c3", "return from a retired map marker pass"),
        Point::keep(SORT, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 41 56 41 57 48 83 ec 50", "sort map window records in place"),
        Point::method(classes::WINDOW, SHOW, 0x1547cc0, "open a filled map window without resetting its children"),
        Point::method(classes::WINDOW, HIDE, 0x1547a50, "close a map window without changing its children"),
        Point::method(classes::WINDOW_GUI, PREPEND, 0x15466d0, "keep map windows behind the HUD in depth order"),
    ]
}

mid_hook! {
    SELECT(ctx) -> Native = 0x10a6e3c, Retired = 0x10a6ea5 => {
        let manager = ctx.rbp;
        if super::super::on_main() && super::super::recording_icons() {
            let batch = state().frames.before_sort();
            if let Some(batch) = batch {
                if let Err(e) = select(&eu4_harmony_core_native::hooked_memory(), manager, &batch) {
                    log_once!("drawing: map window selection failed: {e}");
                    return Exit::Retired;
                }
                if !batch.active() {
                    return Exit::Retired;
                }
            }
        }
        // Replay movsxd rax, [rbp+0x65c] after filtering.
        ctx.rax = unsafe { *((manager + COUNT) as *const i32) as usize };
        Exit::Native
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Filled,
    Repeat,
}

fn open(m: &Memory, Window(root): Window) -> Result<Option<bool>> {
    if m.u8(root + GuiWindow::DEAD)? != 0 || m.ptr(root)? != m.at(classes::WINDOW) || m.ptr(root + GuiWindow::GUI)? != m.at(classes::WINDOW_GUI) {
        return Ok(None);
    }
    Ok(Some(m.u8(root + GuiWindow::OPEN)? != 0))
}

// A camera miss must not erase the visibility decision made by a holder.
// In particular, several holders hide the root *after* successful placement.
fn place(m: &Memory, batch: &Batch, slot: Slot, camera: &Camera, pass: Pass) -> Result<Option<f32>> {
    let Some(window @ Window(root)) = batch.window(slot) else { return Ok(None) };
    let Some(shown) = open(m, window)? else {
        batch.retire(window);
        return Ok(None);
    };
    if pass == Pass::Filled && !shown {
        batch.retire(window);
        return Ok(None);
    }
    let placement = batch.placement(slot);
    let Some(projected) = placement.project(camera) else {
        if shown {
            m.call(m.vslot(root, HIDE)?, &[root])?;
        }
        return Ok(None);
    };
    let position = projected.position.packed();
    if m.u64(root + GuiWindow::POSITION)? != position as u64 {
        SET_POSITION.call(m, [root, position])?;
        if batch.window(slot).is_none() {
            return Ok(None);
        }
    }
    placement.scale.apply(m, batch, slot, projected.depth)?;
    if batch.window(slot).is_none() {
        return Ok(None);
    }
    if !shown {
        m.call(m.vslot(root, SHOW)?, &[root])?;
        if batch.window(slot).is_none() || open(m, window)? != Some(true) {
            return Ok(None);
        }
    }
    Ok(Some(placement.depth_override.unwrap_or(projected.depth)))
}

fn select(m: &Memory, manager: usize, batch: &Batch) -> Result<()> {
    let Some(camera) = batch.origin.as_ref() else { return Ok(()) };
    let count = containers::bounded(m.i32(manager + COUNT)?, containers::MOST)?;
    let list = m.ptr(manager + LIST)?;
    // Both sides of a battle can append the same window. Only its last
    // placement survives. Otherwise a second visit mistakes our own camera
    // hide for a holder's decision and retires the window.
    let mut seen = HashSet::new();
    let mut records = Vec::with_capacity(count);
    for index in (0..count).rev() {
        let record = list + index * STRIDE;
        let window = Window(m.ptr(record)?);
        let slot = batch.slot(window);
        if slot.is_none() || seen.insert(window) {
            records.push((window, slot, record));
        }
    }
    // Run setters in placement order and preserve unrelated native records.
    let mut selected = Vec::new();
    for (window, slot, record) in records.into_iter().rev() {
        let depth = match slot {
            Some(slot) => place(m, batch, slot, camera, Pass::Filled)?,
            None => Some(f32::from_bits(m.u32(record + 8)?)),
        };
        if !batch.active() {
            return Ok(());
        }
        if let Some(depth) = depth {
            selected.push((window, slot, depth));
        }
    }
    // A later setter may have retired an earlier window. Resolve each
    // binding one last time after all callbacks and before native sorting.
    let mut kept = 0usize;
    for (window, slot, depth) in selected {
        if slot.is_some_and(|slot| batch.window(slot).is_none()) {
            continue;
        }
        let output = list + kept * STRIDE;
        m.write(output, &window.0.to_le_bytes())?;
        m.write(output + 8, &depth.to_le_bytes())?;
        kept += 1;
    }
    m.write(manager + COUNT, &(kept as i32).to_le_bytes())?;
    Ok(())
}

// The native sort only compares +8 and moves whole 16-byte records. Supplying
// slots instead of addresses keeps even the sorted results revocable, and
// preserves the native order of ties in lists large enough to partition.
#[repr(C)]
struct Ranked {
    slot: Slot,
    depth: f32,
    reserved: u32,
}

const _: () = assert!(size_of::<Ranked>() == STRIDE && std::mem::offset_of!(Ranked, depth) == 8);

pub(super) fn repeat(m: &Memory, batch: &Batch, camera: &Camera) -> Result<()> {
    let mut order = Vec::new();
    for slot in batch.slots() {
        if let Some(depth) = place(m, batch, slot, camera, Pass::Repeat)? {
            order.push(Ranked { slot, depth, reserved: 0 });
        }
    }
    if order.len() > 1 {
        let records = order.as_mut_ptr_range();
        SORT.call(m, [records.start as usize, records.end as usize, order.len(), 0])?;
    }
    for ranked in order {
        let Some(window @ Window(root)) = batch.window(ranked.slot) else { continue };
        if open(m, window)? == Some(true) {
            let gui = root + GuiWindow::GUI;
            m.call(m.vslot(gui, PREPEND)?, &[gui])?;
        }
    }
    Ok(())
}

pub(in crate::drawing) fn follow_camera(m: &Memory, idler: usize, snapshot: &Snapshot) -> Result<bool> {
    let Some(batch) = &snapshot.0 else { return Ok(false) };
    let camera = Camera::read(m, idler)?;
    let changed = state().frames.begin_follow(batch, &camera);
    if changed {
        let _scope = crate::drawing::panels::uses_ordered_inputs().then(super::published::MarkerPass::enter);
        repeat(m, batch, &camera)?;
        state().frames.complete(batch, camera);
    }
    #[cfg(feature = "dev")]
    report(m, batch)?;
    // Even a pure depth or scale change needs a new draw and hit list.
    Ok(changed)
}

#[cfg(feature = "dev")]
fn report(m: &Memory, batch: &Batch) -> Result<()> {
    use crate::{drawing::camera_test, input::GuiPos};
    if !camera_test::active() {
        return Ok(());
    }
    let mut icons = 0;
    let mut strength = 0;
    for slot in batch.slots() {
        let Some(window @ Window(root)) = batch.window(slot) else { continue };
        if open(m, window)? != Some(true) {
            continue;
        }
        icons += 1;
        let placement = batch.placement(slot);
        if placement.pool <= 3 {
            strength += 1;
            let position = super::projection::Position::from_raw(m.u64(root + GuiWindow::POSITION)?);
            camera_test::strength_window(GuiPos::new(position.x, position.y), placement.size.width, placement.size.height);
        }
    }
    camera_test::icons(icons, strength);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::icons::{
        batch::{Bindings, Placement},
        projection::{Anchor, Position, Size},
        scaling::Scale,
    };
    use eu4_harmony_core_native::test_image::{Image, Object};
    use std::cell::RefCell;

    thread_local! {
        static PREPENDED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
        static ON_HIDE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    }

    extern "C" fn show(root: usize) {
        unsafe { *((root + GuiWindow::OPEN) as *mut u8) = 1 };
    }

    extern "C" fn hide(root: usize) {
        unsafe { *((root + GuiWindow::OPEN) as *mut u8) = 0 };
        if let Some(retire) = ON_HIDE.take() {
            retire();
        }
    }

    extern "C" fn position(root: usize, value: usize) {
        unsafe { *((root + GuiWindow::POSITION) as *mut usize) = value };
    }

    extern "C" fn prepend(gui: usize) {
        PREPENDED.with_borrow_mut(|list| list.push(gui - GuiWindow::GUI));
    }

    extern "C" fn sort(start: *mut Ranked, end: usize, count: usize, flags: usize) {
        if count > 0 && start as usize + count * STRIDE == end && flags == 0 {
            unsafe { std::slice::from_raw_parts_mut(start, count) }.sort_by(|a, b| a.depth.total_cmp(&b.depth));
        }
    }

    fn window(m: &Memory, shown: bool) -> Object {
        Object::new(GuiWindow::POSITION + 8)
            .u64(0, m.at(classes::WINDOW) as u64)
            .u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64)
            .u8(GuiWindow::OPEN, u8::from(shown))
    }

    #[test]
    fn only_camera_hidden_windows_reenter_and_prepend_in_current_depth_order() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .u64(classes::WINDOW + SHOW, show as *const () as u64)
            .u64(classes::WINDOW + HIDE, hide as *const () as u64)
            .u64(classes::WINDOW_GUI + PREPEND, prepend as *const () as u64)
            .function(SET_POSITION.rva(), position as *const ())
            .function(SORT.rva(), sort as *const ());
        let a = window(m, true);
        let b = window(m, false);
        let c = window(m, true);
        let d = window(m, true);
        let retired = window(m, true);
        let mut frames = Bindings::default();
        frames.begin(Camera::test(0., 0.5));
        // Both combat sides can place the same offscreen window (a). A
        // reused visible window (c) must sort at its last placement only.
        let other = window(m, true);
        let inputs =
            [(&retired, 0., None), (&a, 2., None), (&b, 2., None), (&c, 2., None), (&other, 0., None), (&c, 0., None), (&d, 2., Some(0.25)), (&a, 2., None)];
        let order = Object::new(inputs.len() * STRIDE);
        let manager = Object::new(COUNT + 4).u64(LIST, order.at() as u64).i32(COUNT, inputs.len() as i32);
        for (index, (root, x, depth_override)) in inputs.into_iter().enumerate() {
            order.set(index * STRIDE, &root.at().to_le_bytes());
            frames.building.insert(
                Window(root.at()),
                Placement {
                    anchor: Anchor { point: [x, 0., 0.], near: 0., far: 1., province: None, route: None },
                    size: Size { width: 31, height: 17 },
                    screen_offset: [0, 0],
                    #[cfg(feature = "dev")]
                    pool: 0,
                    depth_override,
                    scale: Scale::Fixed,
                },
            );
        }
        let sorting = frames.before_sort().unwrap();
        let callback = sorting.clone();
        ON_HIDE.set(Some(Box::new(move || callback.retire(Window(retired.at())))));
        select(m, manager.at(), &sorting).unwrap();
        assert_eq!(sorting.window(sorting.slot(Window(a.at())).unwrap()), Some(Window(a.at())));
        assert_eq!(m.i32(manager.at() + COUNT).unwrap(), 2);
        assert_eq!(m.ptr(order.at()).unwrap(), other.at());
        assert_eq!(m.ptr(order.at() + STRIDE).unwrap(), c.at());
        assert_eq!(m.u32(order.at() + STRIDE + 8).unwrap(), 0.5f32.to_bits());
        let batch = frames.finish();
        let visible = || [&a, &b, &c, &d].map(|w| m.u8(w.at() + GuiWindow::OPEN).unwrap());
        assert_eq!(visible(), [0, 0, 1, 0]);
        let order_after = |camera| {
            repeat(m, &batch, &camera).unwrap();
            PREPENDED.take()
        };
        assert_eq!(order_after(Camera::test(-2., 0.5)), [d.at(), a.at()]);
        assert_eq!(visible(), [1, 0, 0, 1]);
        assert_eq!(m.ptr(a.at() + GuiWindow::POSITION).unwrap(), Position { x: 944, y: 531 }.packed());
        assert_eq!(order_after(Camera::test(-2., 0.1)), [a.at(), d.at()]);
        assert!(order_after(Camera::test(-2., 1.1)).is_empty());
        assert_eq!(visible(), [0, 0, 0, 0]);
        frames.retire(Window(a.at()));
        assert_eq!(order_after(Camera::test(-2., 0.5)), [d.at()]);
        assert_eq!(visible(), [0, 0, 0, 1]);
        assert_eq!(order_after(Camera::test(0., 0.5)), [other.at(), c.at()]);
        assert_eq!(visible(), [0, 0, 1, 0]);
    }
}
