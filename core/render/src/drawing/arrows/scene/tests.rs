//! Same native shape at both boundaries, with all original storage mutable
//! or already gone by the time the resulting lists are walked.
use super::*;

fn object(progress: &Progress, mesh: usize, wrapped: bool) -> Box<[u8; 0xc0]> {
    let mut raw = Box::new([0; 0xc0]);
    raw[VISIBLE] = 3;
    raw[MESH..MESH + 8].copy_from_slice(&mesh.to_ne_bytes());
    raw[PLACE..PLACE + 8].copy_from_slice(&(std::ptr::from_ref(progress) as usize).to_ne_bytes());
    raw[PATH..PATH + 8].copy_from_slice(&16usize.to_ne_bytes());
    raw[PATH + 8..PATH + 16].copy_from_slice(&(16usize + 4 * 12).to_ne_bytes());
    raw[WRAPPED] = u8::from(wrapped);
    raw[BOUNDS..BOUNDS + 4].copy_from_slice(&(-1.0f32).to_ne_bytes());
    raw[WRAP_BOUNDS..WRAP_BOUNDS + 4].copy_from_slice(&5631f32.to_ne_bytes());
    raw[SHIFT..SHIFT + 4].copy_from_slice(&5632f32.to_ne_bytes());
    raw
}

fn frame(mesh: usize, flag: u8) -> Result<Resident> {
    let progress = Progress { first: 0x7fc0_1234, current: 0x8000_0000, secondary: 42, advance: 123, flag, ..Default::default() };
    let a = object(&progress, mesh, true);
    let b = object(&progress, 0, false);
    let first = [a.as_ptr() as usize, b.as_ptr() as usize, a.as_ptr() as usize];
    let other = [first[1], first[0]];
    let style = Style { prefix: [0; TEXTURES], textures: [2, 8, 0, 11], gap: [0; EFFECT - TEXTURES - 16], effect: u32::MAX };
    let typ = std::ptr::from_ref(&style) as usize;
    let main = [Bucket::default(), Bucket { style: typ, pointers: Span::of(&first) }];
    let left = [Bucket { style: typ, pointers: Span::of(&other) }];
    let headers = [Span::of(&main), Span::of(&left), Span::of(&main), Span::default(), Span::default(), Span::default()];
    Resident::capture(&Memory { base: 0 }, headers.as_ptr() as usize)
}

#[test]
fn progress_preserves_every_bit_and_both_flag_branches() {
    let m = Memory { base: 0 };
    for flag in [0u8, 1, 255] {
        let p = Progress { first: 0x7fc0_1111, current: 0x8000_0000, secondary: 0x1234_5678, advance: 0xffff_ffff, flag, ..Default::default() };
        let q = Progress::read(&m, std::ptr::from_ref(&p) as usize).unwrap();
        let last = if flag == 0 { [0xbf80_0000; 2] } else { [0, 0x7fc0_1111] };
        assert_eq!(q.values(), [0x7fc0_1111, 0x8000_0000, 0x1234_5678, 0xffff_ffff, last[0], last[1]]);
    }
}

#[test]
fn private_lists_keep_the_native_order_progress_and_wrap_boxes_after_the_place_is_gone() {
    let mesh = [42u32, 0, 20];
    let view = Arc::new(frame(mesh.as_ptr() as usize, 1).unwrap());
    assert_eq!(view.objects.len(), 2);
    assert_eq!(view.frame.views[0][0].order, [0, 1, 0]);
    assert_eq!(view.frame.views[1][0].order, [1, 0]);
    assert_eq!(view.frame.views[2][0].order, [0, 1, 0]);
    for (v, groups) in view.frame.views.iter().enumerate() {
        let header = view.headers[v];
        assert_eq!(header.end - header.start, groups.len() * GROUP);
        for (i, group) in groups.iter().enumerate() {
            // All pointers must survive moving the completed Resident into its Arc.
            let bucket = unsafe { &*((header.start + i * GROUP) as *const Bucket) };
            let style = unsafe { &*(bucket.style as *const Style) };
            assert_eq!(style.textures, [2, 8, 0, 11]);
            assert_eq!(style.effect, u32::MAX);
            for (j, &id) in group.order.iter().enumerate() {
                let ptr = unsafe { *((bucket.pointers.start as *const usize).add(j)) };
                assert_eq!(ptr, std::ptr::from_ref(&view.objects[id]) as usize);
                let obj = unsafe { &*(ptr as *const Object) };
                assert_eq!(obj.mesh, if id == 0 { mesh.as_ptr() as usize } else { 0 });
                assert_eq!(obj.boxes.wrapped, u8::from(id == 0));
                assert_eq!(obj.boxes.primary[0], (-1f32).to_bits());
                assert_eq!(obj.boxes.shifted[0], 5631f32.to_bits());
                assert_eq!(obj.boxes.shift, 5632f32.to_bits());
                assert_eq!(unsafe { &*(obj.progress as *const Progress) }.values(), [0x7fc0_1234, 0x8000_0000, 42, 123, 0, 0x7fc0_1234]);
            }
        }
    }
}

#[test]
fn malformed_route_and_auxiliary_view_refuse_publication() {
    let mesh = [41u32, 0, 20];
    assert!(frame(mesh.as_ptr() as usize, 0).is_err());
    let mut headers = [Span::default(); CAMERAS];
    let list = [0usize];
    let buckets = [Bucket { style: 0, pointers: Span::of(&list) }];
    headers[4] = Span::of(&buckets);
    assert!(Resident::capture(&Memory { base: 0 }, headers.as_ptr() as usize).is_err());
    headers[4] = Span::default();
    let none = Resident::capture(&Memory { base: 0 }, headers.as_ptr() as usize).unwrap();
    assert!(none.objects.is_empty());
    assert!(none.headers.iter().all(|v| v.start == v.end));
}

#[test]
fn reroute_then_deselection_waits_for_the_last_view_even_after_reset() {
    let mesh = [42u32, 0, 20];
    let handle = mesh.as_ptr() as usize;
    let old = Arc::new(frame(handle, 0).unwrap());
    let published = old.snapshot();
    let mut state = Store { current: Some(old), ..Default::default() };
    assert!(state.detach(handle, false));
    assert!(state.take_ready().is_empty());
    let new = Arc::new(frame(0, 1).unwrap());
    assert!(!new.matches(&published));
    state.current = Some(new);
    assert_eq!(state.take_ready(), [handle]);
    assert!(state.take_ready().is_empty());
    // The game can reuse a released address for a completely different mesh.
    let reused = Arc::new(frame(handle, 1).unwrap());
    assert!(!reused.matches(&published));
    state.current = Some(reused);
    state.readers = 1;
    state.current = None;
    assert!(state.detach(handle, true));
    assert!(state.take_ready().is_empty());
    state.readers = 0;
    assert_eq!(state.take_ready(), [handle]);
    assert!(!state.detach(handle, false));
    assert!(state.take_ready().is_empty());
}
