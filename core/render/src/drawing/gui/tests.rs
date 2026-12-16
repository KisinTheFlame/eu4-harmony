use super::*;
use eu4_harmony_core_native::test_image::Object;

#[test]
fn scissor_intersection_keeps_native_word_order_and_rejects_empty_edges() {
    let clipped = Rect { left: -3, top: -4, right: 1900, bottom: 800 }.intersect(1440, 720).unwrap();
    assert_eq!(clipped, Rect { left: 0, top: 0, right: 1440, bottom: 720 });
    assert_eq!(Rect { left: 1440, right: 1441, ..clipped }.intersect(1440, 720), None);
    assert_eq!(Rect { top: -8, bottom: -1, ..clipped }.intersect(1440, 720), None);
    let inside = Rect { left: 7, top: 8, right: 20, bottom: 13 };
    assert_eq!(inside.intersect(1440, 720), Some(inside));
}

#[test]
fn the_last_partial_run_drains_before_reentry_and_never_survives_a_list() {
    let mut batch = Batch::new();
    let mut counts = Counts::default();
    let mut output = Vec::new();
    for id in 0..LIMIT * 2 + 3 {
        batch.push(id, &mut counts, |v| output.push(*v));
    }
    assert_eq!(output.len(), LIMIT * 2);
    batch.flush(&mut counts, |v| output.push(*v));
    output.push(99); // native draw
    batch.push(100, &mut counts, |v| output.push(*v));
    batch.flush(&mut counts, |v| output.push(*v));
    batch.flush(&mut counts, |_| panic!("repeated a draw"));
    assert_eq!(output, (0..LIMIT * 2 + 3).chain([99, 100]).collect::<Vec<_>>());
    assert_eq!((counts.batches, counts.multi), (4, 3));
    assert!(batch.items.iter().all(Option::is_none));
    assert!(size_of::<Batch<Command>>() <= 3072);
}

#[test]
fn an_early_end_or_nested_frame_cannot_steal_the_next_tree() {
    let frame = enter(false);
    let first = NEXT.take().unwrap();
    assert!(!first.l1 && !first.overlay);
    assert!(NEXT.take().is_none());
    NEXT.set(Some(Pass { overlay: true, ..first }));
    {
        let _inner = enter(true);
        let inner = NEXT.get().unwrap();
        assert!(inner.l1 && !inner.overlay);
    }
    let second = NEXT.get().unwrap();
    assert!(!second.l1 && second.overlay);
    drop(frame);
    assert!(NEXT.take().is_none());
}

#[test]
fn native_draw_uses_the_original_draw_method_and_transform_but_reloads_the_time_method() {
    extern "C" fn state(node: usize) -> u16 {
        unsafe { *(node as *mut usize) = *((node + 8) as *const usize) };
        0xbeef
    }
    extern "C" fn time(_: usize) -> f32 {
        3.25
    }
    extern "C" fn draw(node: usize, graphics: usize, context: usize, transform: usize, t: f32, visual: u16, extra: usize) {
        let correct = graphics != 0 && context == 123 && transform == node + TRANSFORM && t == 3.25 && visual == 0xbeef && extra == 0;
        unsafe { *(transform as *mut u32) = u32::from(correct) };
    }
    let original = Object::new(STATE + 8).u64(STATE, state as *const () as u64).u64(DRAW, draw as *const () as u64);
    let changed = Object::new(TIME + 8).u64(TIME, time as *const () as u64);
    let live = Object::new(CLIPPED + 1).u64(0, original.at() as u64).u64(8, changed.at() as u64);
    let outside = Object::new(CLIPPED + 1).u8(CLIPPED, 1);
    let window = Object::new(CLIPPED + 1).u64(0, WINDOW as u64);
    let list = Object::new(24).vector(0, &[outside.at() as u64, live.at() as u64, window.at() as u64]);
    let graphics = Object::new(WIDTH + 8).i32(WIDTH, 1920).i32(HEIGHT, 1080);
    let m = Memory { base: 0 };
    let target = Target { graphics: graphics.at(), context: 123 };
    let counts = dispatch(&m, &target, list.at(), 3, |_| panic!("unexpected command"));
    assert_eq!((counts.culled, counts.native, counts.containers), (1, 1, 1));
    assert_eq!(m.u32(live.at() + TRANSFORM), Ok(1));
}

#[test]
fn dispatch_and_backend_addresses_are_verified() {
    let mut declared = eu4_harmony_core_native::objects::points();
    declared.extend((crate::drawing::SPEED_UP.points)());
    let checked = eu4_harmony_core_native::points::Checked::of(&declared);
    for address in [LIST, NATIVE, DONE, WINDOW, TEXT, SPRITE, ICON, SET_RASTERIZER, SET_SCISSOR] {
        assert!(checked.contains(address), "{address:#x}");
    }
}
