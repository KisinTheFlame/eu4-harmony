use super::*;

fn capture(inconsistent: bool) -> Result<Resident> {
    let m = Memory { base: 0 };
    let parts = [[0u8; PART_SIZE]; 2];
    let geometry = [Span::of(&parts), Span::of(&parts[..1])];
    let mut kind = [0usize; 16];
    unsafe {
        (kind.as_mut_ptr().byte_add(GEOMETRY) as *mut Span).write(Span::of(&geometry));
    }
    let mut materials = [[3u32; 12], [5u32; 12]];
    let levels = [Span::of(&materials[..if inconsistent { 1 } else { 2 }]), Span::of(&materials[1..])];
    let mut colors = [0u8; 96];
    colors[95] = 42;
    let mut object = Object::default();
    object.kind = kind.as_ptr() as usize;
    object.levels = Span::of(&levels);
    object.constants = colors.as_ptr() as usize;
    object.size = 96;
    object.translucent = 1;
    object.sampler = 4;
    object.textures = [10, 34, 53, 5, 0, 22];
    object.animation = 0xbeef;
    let mut ring = Object::default();
    ring.kind = object.kind;
    ring.levels = object.levels;
    let a = Draw { level: 0, padding: u32::MAX, object: std::ptr::from_ref(&object) as usize, transform: [0xff80_0000; 16] };
    let b = Draw { object: std::ptr::from_ref(&ring) as usize, transform: [0x7fc0_4321; 16], ..a };
    let c = Draw { transform: [0x8000_0000; 16], ..a };
    let opaque = [a, b, a];
    let other = [b, Draw { level: 1, ..a }];
    let shadow = [c];
    let empty = Span::default();
    let views = [[Span::of(&opaque), empty, Span::of(&other)], [empty, Span::of(&opaque), empty], [Span::of(&other), Span::of(&shadow), Span::of(&other)]];
    let mut v = Values::default();
    let mut bound = Resident::default();
    bound.capture(&m, &mut v, views.each_ref().map(|view| view.as_ptr() as usize))?;
    let original = object.kind;
    materials.fill([0; 12]);
    colors.fill(0);
    bound.bind(Arc::new(v));
    assert_eq!(bound.objects[0].kind, original);
    Ok(bound)
}

#[test]
fn order_and_exact_matrices_survive_repeated_roots_selection_and_the_wrapped_views() {
    let b = capture(false).unwrap();
    assert_eq!(b.objects.len(), 3);
    assert_eq!(b.draws.len(), 11);
    assert_eq!(b.values.passes[2][2], b.values.passes[0][2]);
    assert_eq!(b.values.order.iter().map(|s| s.slot).collect::<Vec<_>>(), [0, 1, 0, 1, 0, 0, 1, 0, 1, 0, 2]);
    let b = Arc::new(b);
    for (pass, views) in b.headers.iter().enumerate() {
        for (view, span) in views.iter().enumerate() {
            let range = b.values.passes[pass][view].clone();
            assert_eq!(span.count::<Draw>(11).unwrap(), range.len());
            for (i, cmd) in b.values.order[range].iter().enumerate() {
                let draw = unsafe { &*(span.start as *const Draw).add(i) };
                let idx = cmd.slot as usize;
                assert_eq!(draw.transform, [[0xff80_0000; 16], [0x7fc0_4321; 16], [0x8000_0000; 16]][idx]);
                assert_eq!(draw.object, std::ptr::from_ref(&b.objects[idx]) as usize);
                let object = unsafe { &*(draw.object as *const Object) };
                if idx == 1 {
                    assert_eq!(object.constants, 0);
                    assert_eq!(object.animation, 0);
                } else {
                    assert_eq!(object.animation, 0xbeef);
                    assert_eq!(object.size, 96);
                    assert_eq!(unsafe { *((object.constants + 95) as *const u8) }, 42);
                    assert_eq!(object.textures, [10, 34, 53, 5, 0, 22]);
                    assert_eq!(object.translucent, 1);
                    assert_eq!(object.sampler, 4);
                }
                let material = unsafe { *(object.levels.start as *const Span) };
                assert_eq!(unsafe { *(material.start as *const [[u32; 12]; 2]) }, [[3; 12], [5; 12]]);
            }
        }
    }
}

#[test]
fn shadows_share_only_an_exact_ordered_match_of_every_consumed_word() {
    let m = Memory { base: 0 };
    let opaque = [Draw::default(); 37];
    let mut shadow = opaque;
    shadow[36].padding = 99;
    assert!(same_draws(&m, shadow.as_ptr() as usize, &opaque).unwrap());
    for difference in [Draw { object: 4, ..opaque[0] }, Draw { level: 1, ..opaque[0] }, Draw { transform: [0x8000_0000; 16], ..opaque[0] }] {
        shadow[36] = difference;
        assert!(!same_draws(&m, shadow.as_ptr() as usize, &opaque).unwrap());
    }
}

#[test]
fn a_second_camera_can_select_another_detail_level_of_the_same_placement() {
    let b = capture(false).unwrap();
    let a = &b.draws[0];
    let other = &b.draws[4];
    assert_eq!(a.object, other.object);
    assert_eq!(a.level, 0);
    assert_eq!(other.level, 1);
    let object = unsafe { &*(other.object as *const Object) };
    let lower = unsafe { *(object.levels.start as *const Span).add(other.level as usize) };
    assert_eq!(lower.end - lower.start, MATERIAL_SIZE);
    assert_eq!(unsafe { *(lower.start as *const [u32; 12]) }, [5; 12]);
}

#[test]
fn stale_generations_survive_neither_animation_replacement_nor_object_reuse() {
    let initial = Arc::new(capture(false).unwrap());
    let old = initial.values.clone();
    let mut state = Store { current: Some(initial), ..Store::default() };
    state.retire(0x7777);
    assert!(state.usable().is_some());
    state.retire(0xbeef);
    assert!(state.usable().is_none());
    let next = Arc::new(capture(false).unwrap());
    assert!(!Arc::ptr_eq(&old, &next.values));
    let mesh = *next.instances.keys().next().unwrap();
    state.current = Some(next);
    state.retired = false;
    state.retire(mesh);
    assert!(state.usable().is_none());
    state.reset();
    assert_eq!(state.epoch, 1);
    assert!(state.usable().is_none());
}

#[test]
fn inconsistent_material_table_rejects_the_entire_scene() {
    assert!(capture(true).is_err());
}

#[test]
fn an_empty_scene_replaces_all_nine_lists() {
    let mut b = capture(false).unwrap();
    let empty = [Span::default(); 3];
    let mut v = Values::default();
    b.capture(&Memory { base: 0 }, &mut v, [empty.as_ptr() as usize; 3]).unwrap();
    b.bind(Arc::new(v));
    assert!(b.headers.iter().flatten().all(|s| s.start == s.end));
    assert!(b.objects.is_empty() && b.draws.is_empty() && b.levels.is_empty());
    assert!(!b.contains(0xbeef));
}
