use super::*;
use scene::{Kind, Node, Root, Sphere};
use std::ops::Range;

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
    let mut bound = Resident::default();
    let mut values = Values::default();
    let mesh = std::ptr::from_ref(&object) as usize;
    let other = std::ptr::from_ref(&ring) as usize;
    for (instance, mut raw, x) in [(mesh, object, 0.), (other, ring, 1.), (mesh, object, 100.)] {
        raw.transform = [0x7fc0_4321; 16];
        raw.transform[12..15].copy_from_slice(&[x, 0f32, -0.].map(f32::to_bits));
        bound.capture_object(&m, &mut values, instance, raw, 0)?;
    }
    let scene = &mut values.scene;
    scene.kinds.push(Kind { thresholds: 0..2, transparent: false, opaque: true });
    scene.thresholds.extend([0., 16.]);
    // The child is submitted with its root. A different root reuses the
    // same instance with a different matrix near the opposite map edge.
    for (x, slots) in [(0., 0..2), (100., 2..3)] {
        scene.roots.push(Root { owner: None, bucket: None, sphere: Some(Sphere { center: [x, 0., 0.], radius: 1., distance_squared: 100. }), slots });
    }
    scene.members.extend([0, 1]);
    for tree in &mut scene.trees {
        tree.push(node(0..2, 1));
    }
    let original = object.kind;
    materials.fill([0; 12]);
    colors.fill(0);
    bound.bind(Arc::new(values));
    assert_eq!(bound.objects[0].kind, original);
    Ok(bound)
}

fn node(members: Range<usize>, after: usize) -> Node {
    Node { min: [-1.; 3], max: [1.; 3], members, after }
}

fn eye(x: f32) -> Option<Frustum> {
    Some(Frustum { eye: [x, 0., 0.], ..Default::default() })
}

#[test]
fn one_frozen_scene_supports_global_jumps_and_both_wraps_without_duplicate_submissions() {
    let b = capture(false).unwrap();
    let mut projected = Projected::default();
    let first = std::ptr::from_ref(&b.objects[0]) as usize;
    let child = std::ptr::from_ref(&b.objects[1]) as usize;
    let last = std::ptr::from_ref(&b.objects[2]) as usize;
    for (views, expected) in [
        ([eye(0.), None, None], [Some(0), None]),
        ([eye(100.), None, None], [None, Some(0)]),
        ([eye(0.), eye(100.), None], [Some(0), Some(1)]),
        ([eye(100.), None, eye(0.)], [Some(2), Some(0)]),
        ([eye(0.), eye(0.), eye(100.)], [Some(0), Some(2)]),
        ([eye(50.), None, None], [None, None]),
    ] {
        projected.select(&b, &views, &[]).unwrap();
        assert_eq!(projected.roots, expected);
        assert_eq!(projected.visible, [expected[0].is_some(), expected[0].is_some(), expected[1].is_some()]);
        for view in 0..3 {
            let near = expected[0] == Some(view);
            let far = expected[1] == Some(view);
            let draws = |pass: usize| -> Vec<usize> { projected.draws[pass][view].iter().map(|d| d.object).collect() };
            assert_eq!(draws(0), if near { vec![child] } else { vec![] });
            assert_eq!(
                draws(1),
                if near {
                    vec![first]
                } else if far {
                    vec![last]
                } else {
                    vec![]
                }
            );
            assert_eq!(
                draws(2),
                if near {
                    vec![first, child]
                } else if far {
                    vec![last]
                } else {
                    vec![]
                }
            );
            for pass in 0..3 {
                let header = projected.headers[pass][view];
                let list = &projected.draws[pass][view];
                assert_eq!(header.count::<Draw>(3).unwrap(), list.len());
                assert_eq!(header.start, list.as_ptr() as usize);
                for command in list {
                    assert_eq!(command.transform[0], 0x7fc0_4321);
                    assert_eq!(command.transform[14], (-0f32).to_bits());
                }
            }
        }
    }
}

#[test]
fn detail_and_visibility_compare_exact_thresholds_and_preserve_bound_resources() {
    let b = capture(false).unwrap();
    let mut projected = Projected::default();
    assert_eq!(b.values.materials.len(), 3);
    for (x, level) in [(0., 0), (4., 1), (3., 0)] {
        projected.select(&b, &[eye(x), None, None], &[]).unwrap();
        let draw = projected.draws[1][0][0];
        assert_eq!(draw.level, level);
        let object = unsafe { &*(draw.object as *const Object) };
        assert_eq!(object.animation, 0xbeef);
        assert_eq!(object.size, 96);
        assert_eq!(unsafe { *((object.constants + 95) as *const u8) }, 42);
        assert_eq!(object.textures, [10, 34, 53, 5, 0, 22]);
        assert_eq!(object.sampler, 4);
        let material = unsafe { *(object.levels.start as *const Span).add(draw.level as usize) };
        assert_eq!(unsafe { *(material.start as *const [u32; 12]) }, [if level == 0 { 3 } else { 5 }; 12]);
    }
    projected.select(&b, &[eye(10.), None, None], &[]).unwrap();
    assert!(projected.roots.iter().all(Option::is_none));
}

#[test]
fn clipped_child_nodes_skip_descendants_but_the_root_is_unconditional() {
    let mut b = capture(false).unwrap();
    let scene = &mut Arc::get_mut(&mut b.values).unwrap().scene;
    scene.trees[0] = vec![node(0..0, 3), node(0..0, 3), node(0..1, 3)];
    scene.trees[0][1].min[0] = 5.;
    let mut projected = Projected::default();
    let mut view = Frustum::default();
    view.planes[0] = [1., 0., 0., 1.];
    projected.select(&b, &[Some(view), None, None], &[]).unwrap();
    assert_eq!(projected.roots, [None, None]);
    let scene = &mut Arc::get_mut(&mut b.values).unwrap().scene;
    scene.trees[0][0].min[0] = 5.;
    scene.trees[0][0].members = 0..1;
    projected.select(&b, &[Some(view), None, None], &[]).unwrap();
    assert_eq!(projected.roots, [Some(0), None]);
    view.planes[0][3] = 1.001;
    projected.select(&b, &[Some(view), None, None], &[]).unwrap();
    assert_eq!(projected.roots, [None, None]);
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
fn selected_stacks_use_the_current_wrap_and_cull_the_translated_sphere() {
    use crate::drawing::{
        icons::province::Province,
        publication::{MapUnitKind, ProvinceId},
    };
    let mut bound = capture(false).unwrap();
    let scene = &mut Arc::get_mut(&mut bound.values).unwrap().scene;
    scene.trees = Default::default();
    scene.provinces = vec![Province::default(), Province { center: [100, 0], ..Province::default() }];
    bound.rings = std::array::from_fn(|i| {
        Some(Root { owner: None, bucket: None, sphere: Some(Sphere { center: [0.; 3], radius: 1., distance_squared: 100. }), slots: i..i + 1 })
    });
    let mut projected = Projected::default();
    let ring = rings::Ring { kind: MapUnitKind::Navy, province: ProvinceId::new(1).unwrap(), pos: [101f32, 1., 0.].map(f32::to_bits) };
    for view in [0, 2, 1] {
        let mut cameras = [eye(0.); 3];
        cameras[view] = eye(100.);
        projected.select(&bound, &cameras, &[ring]).unwrap();
        assert_eq!(projected.draws[0].iter().map(Vec::len).sum::<usize>(), 1);
        let [draw] = &projected.draws[0][view][..] else { panic!() };
        assert_eq!(draw.level, 0);
        assert_eq!(draw.object, std::ptr::from_ref(&bound.objects[1]) as usize);
        assert_eq!(draw.transform, [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 101., 1., 0., 1.].map(f32::to_bits));
        assert_eq!(projected.visible, [false, true, false]);
        let army = rings::Ring { kind: MapUnitKind::Army, pos: [105f32, 0., 0.].map(f32::to_bits), ..ring };
        projected.select(&bound, &cameras, &[army]).unwrap();
        assert_eq!(projected.draws[1][view][0].level, 1);
        assert_eq!(projected.visible, [true, false, false]);
        projected.select(&bound, &cameras, &[]).unwrap();
        assert!(projected.draws.iter().flatten().all(Vec::is_empty));
        cameras[view] = eye(111.);
        projected.select(&bound, &cameras, &[ring]).unwrap();
        assert!(projected.draws.iter().flatten().all(Vec::is_empty));
    }
}

#[test]
fn inconsistent_material_table_rejects_the_entire_scene() {
    assert!(capture(true).is_err());
}

#[test]
fn an_empty_scene_replaces_all_nine_lists() {
    let mut b = capture(false).unwrap();
    let mut projected = Projected::default();
    projected.select(&b, &[eye(0.), None, None], &[]).unwrap();
    b.clear(&mut Values::default());
    b.bind(Arc::default());
    projected.select(&b, &[eye(0.), None, None], &[]).unwrap();
    assert!(projected.headers.iter().flatten().all(|s| s.start == s.end));
    assert!(b.objects.is_empty() && projected.visible.is_empty() && b.levels.is_empty());
    assert!(!b.contains(0xbeef));
}

#[test]
fn reconciliation_releases_only_the_sealed_prefix_even_at_capacity() {
    let mut pool = Retirements::default();
    for mesh in 1..=MAX_DEFERRED_MESHES {
        assert!(!pool.pressured());
        pool.push(mesh, 1);
    }
    assert!(pool.pressured());
    let stamp = pool.latest;
    pool.push(0xfeed, 3);
    let released = pool.take_through(stamp);
    assert!(pool.take_through(stamp).is_empty());
    assert!(!pool.pressured());
    assert!(released.iter().map(|m| (m.mesh, m.free)).eq((1..=MAX_DEFERRED_MESHES).map(|mesh| (mesh, 1))));
    let remaining = pool.take_through(pool.latest);
    assert_eq!(remaining.len(), 1);
    assert_eq!((remaining[0].mesh, remaining[0].free), (0xfeed, 3));
}

#[test]
fn bone_attached_child_draws_follow_live_skeleton_matrices_across_display_frames() {
    use eu4_harmony_core_native::test_image::Object as TestObj;

    let m = Memory { base: 0 };
    let skel = TestObj::new(8).i32(0, 2);
    let write_bone_1 = |bones: &TestObj, mat: [f32; 16]| {
        for (i, v) in mat.into_iter().enumerate() {
            bones.set(64 + i * 4, &v.to_bits().to_le_bytes());
        }
    };
    let bones = TestObj::new(128);
    write_bone_1(
        &bones,
        [
            1f32, 0., 0., 0., //
            0., 1., 0., 0., //
            0., 0., 1., 0., //
            3., 4., 5., 1.,
        ],
    );
    let anim = TestObj::new(0x20).u64(scene::ANIM_SKELETON, skel.at() as u64).u64(scene::ANIM_LOCAL_BONES, bones.at() as u64);

    let mut bound = capture(false).unwrap();
    let parent_world = [
        1f32, 0., 0., 0., //
        0., 1., 0., 0., //
        0., 0., 1., 0., //
        10., 20., 30., 1.,
    ];
    let child_local = scale_axes(
        [
            1f32, 0., 0., 0., //
            0., 1., 0., 0., //
            0., 0., 1., 0., //
            0.5, 1.5, -2.0, 1.,
        ],
        2.0,
    );
    {
        let values = Arc::get_mut(&mut bound.values).unwrap();
        values.placements[0].transform = f32_to_words(parent_world);
        values.placements[1].attachment = Some(ChildAttachment::Bone { parent: ParentMatrix::Slot(0), bone: 1, local_from_bone: child_local });
    }
    bound.attachment_animations[1] = anim.at();
    bound.has_dynamic_attachments = true;

    let mut projected = Projected::default();
    projected.select(&bound, &[eye(0.), None, None], &[]).unwrap();
    projected.update_attachments(&m, &bound).unwrap();

    let child_ptr = std::ptr::from_ref(&bound.objects[1]) as usize;
    let read_child_translation = |p: &Projected| -> [f32; 3] {
        let draw = p.draws[0][0].iter().find(|d| d.object == child_ptr).expect("child opaque draw");
        [f32::from_bits(draw.transform[12]), f32::from_bits(draw.transform[13]), f32::from_bits(draw.transform[14])]
    };
    // v_world = child_local_pos + bone_1_pos + parent_pos = (0.5 + 3 + 10, 1.5 + 4 + 20, -2 + 5 + 30)
    assert_eq!(read_child_translation(&projected), [13.5, 25.5, 33.0]);
    let draw = projected.draws[0][0].iter().find(|d| d.object == child_ptr).unwrap();
    assert_eq!(f32::from_bits(draw.transform[0]), 2.0, "uniform entity scale applies to basis axes");

    // Step bone 1 pose in place (as 144Hz animations::advance_visible does between publications)
    write_bone_1(
        &bones,
        [
            1f32, 0., 0., 0., //
            0., 1., 0., 0., //
            0., 0., 1., 0., //
            7., -1., 2., 1.,
        ],
    );
    projected.select(&bound, &[eye(0.), None, None], &[]).unwrap();
    projected.update_attachments(&m, &bound).unwrap();
    assert_eq!(read_child_translation(&projected), [17.5, 20.5, 30.0]);
}
