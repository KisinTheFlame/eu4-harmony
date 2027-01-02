use super::*;

fn object(kind: &[usize; 8], instance: usize, enabled: bool) -> [usize; 13] {
    let mut object = [0; 13];
    object[0] = VTABLE;
    object[KIND / 8] = kind.as_ptr() as usize;
    object[FLAGS / 8] = usize::from(enabled);
    object[INSTANCE / 8] = instance;
    object[SCALE / 8] = 0x3f80_0000;
    object
}

fn attach(bindings: &mut Bindings, root: usize, objects: &[&[usize; 13]], camera_visibility: bool) -> Result<()> {
    eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
    let pointers: Vec<_> = objects.iter().map(|o| o.as_ptr() as usize).collect();
    let attachments: Vec<_> = pointers.iter().map(|p| std::ptr::from_ref(p) as usize).collect();
    let mut entity = [0; 18];
    let list = Span::of(&attachments);
    entity[ATTACHMENTS / 8] = list.first;
    entity[ATTACHMENTS_END / 8] = list.end;
    bindings.capture(&Memory { base: 0 }, entity.as_ptr() as usize, root, camera_visibility)
}

fn read_view(view: usize) -> Vec<Vec<usize>> {
    let m = Memory { base: 0 };
    let header = headers(view * 3) + view * size_of::<Span>();
    let start = m.ptr(header).unwrap();
    let end = m.ptr(header + 8).unwrap();
    (start..end)
        .step_by(size_of::<Group>())
        .map(|group| {
            let items = m.ptr(group + 8).unwrap();
            let limit = m.ptr(group + 16).unwrap();
            (items..limit)
                .step_by(8)
                .map(|item| {
                    let draw = m.ptr(item).unwrap();
                    assert_eq!(m.u8(draw + FLAGS).unwrap(), 1);
                    assert_eq!(m.u32(draw + SCALE).unwrap(), 0x3f80_0000);
                    m.ptr(draw + INSTANCE).unwrap()
                })
                .collect()
        })
        .collect()
}

#[test]
fn same_bindings_follow_the_selected_roots_through_both_wraps_and_zoom() -> Result<()> {
    let m = Memory { base: 0 };
    let mut bindings = Bindings { enabled: Some(true), ..Bindings::default() };
    let first = [0usize; 8];
    let mut second = first;
    second[KIND_ORDER / 8] = 1;
    let a = object(&second, 1, true);
    let b = object(&first, 2, true);
    let c = object(&second, 3, true);
    let hidden = object(&first, 4, false);
    attach(&mut bindings, 0, &[&a, &b, &hidden], false)?;
    attach(&mut bindings, 1, &[&c, &c], false)?;
    let old = [a.as_ptr() as usize];
    let group = [Group { kind: second.as_ptr() as usize, objects: Span::of(&old) }];
    let views = [Span::of(&group), Span::default(), Span::default()];
    bindings.read_lists(&m, views.as_ptr() as usize)?;
    assert!(bindings.contains(3));
    let outer = bindings.project(&m, 0, &[Some(0), None], false)?;
    assert_eq!(read_view(0), [vec![2], vec![1]]);
    for view in [1, 2, 0] {
        let _guard = bindings.project(&m, 0, &[None, Some(view)], false)?;
        assert_eq!(read_view(view), [vec![3]]);
        assert!(read_view((view + 1) % 3).is_empty());
        ACTIVE.with_borrow(|a| assert_eq!(a.as_ref().unwrap().visible, [3]));
    }
    assert_eq!(read_view(0), [vec![2], vec![1]]);
    drop(outer);
    let guard = bindings.project(&m, 0, &[Some(2), Some(2)], false)?;
    assert_eq!(read_view(2), [vec![2], vec![1, 3]]);
    drop(guard);
    let guard = bindings.project(&m, 0, &[None, None], false)?;
    assert!((0..3).all(|v| read_view(v).is_empty()));
    drop(guard);
    bindings.reset();
    assert!(!bindings.contains(3));
    assert!(ACTIVE.with_borrow(Option::is_none));
    Ok(())
}

#[test]
fn camera_activation_is_scoped_and_does_not_wake_hidden_children() -> Result<()> {
    let m = Memory { base: 0 };
    let mut bindings = Bindings { enabled: Some(true), ..Bindings::default() };
    let mut root = [0u8; 0x58];
    let mut child = [0u8; 0x58];
    let kind = [0usize; 8];
    let root_instance = root.as_mut_ptr() as usize;
    let child_instance = child.as_mut_ptr() as usize;
    attach(&mut bindings, 0, &[&object(&kind, root_instance, false)], true)?;
    attach(&mut bindings, 0, &[&object(&kind, child_instance, false)], false)?;
    let mut projected = Projection::default();
    projected.build(&bindings, &[Some(1)]);
    assert_eq!(projected.visible, [root_instance]);
    let result = projected.with_active(&m, |_| {
        assert_eq!(root[PARTICLE_INST_ACTIVE], 1);
        assert_eq!(child[PARTICLE_INST_ACTIVE], 0);
        assert!(latch(&m, &[root_instance, 0]).is_err());
        assert_eq!(root[PARTICLE_INST_VISIBLE], 0);
        Err("step failed".into())
    });
    assert!(result.is_err());
    assert_eq!(root[PARTICLE_INST_ACTIVE], 0);
    // A native callback may already have enabled the instance since
    // capture. A display turn must leave that newer value in place.
    root[PARTICLE_INST_ACTIVE] = 1;
    projected.with_active(&m, |_| Ok(()))?;
    assert_eq!(root[PARTICLE_INST_ACTIVE], 1);
    projected.build(&bindings, &[None]);
    assert!(projected.wake.is_empty());
    Ok(())
}

#[test]
fn previous_latches_only_survive_for_instances_outside_the_map() -> Result<()> {
    let m = Memory { base: 0 };
    let mut instances = [[0u8; 0x58]; 3];
    let mut pointers = instances.each_mut().map(|instance| {
        instance[PARTICLE_INST_ACTIVE] = 1;
        instance[PARTICLE_INST_VISIBLE] = 1;
        instance.as_mut_ptr() as usize
    });
    let mut manager = [0usize; 8];
    manager[PARTICLE_MGR_BEGIN / 8] = pointers.as_mut_ptr() as usize;
    manager[PARTICLE_MGR_END / 8] = Span::of(&pointers).end;
    manager[PARTICLE_MGR_CULL_FLAG / 8] = 1 << 32;
    let mut bindings = Bindings { enabled: Some(true), manager: manager.as_ptr() as usize, ..Bindings::default() };
    snapshot_visible_particles(&m, bindings.manager);
    for instance in &mut instances {
        instance[PARTICLE_INST_VISIBLE] = 0;
    }
    let kind = [0usize; 8];
    attach(&mut bindings, 0, &[&object(&kind, pointers[0], true)], false)?;
    // Another scene replaced one instance between the native step and capture.
    pointers[2] = 0;
    let views = [Span::default(); MESH_VIEW_COUNT];
    bindings.read_lists(&m, views.as_ptr() as usize)?;
    assert_eq!(bindings.other_scenes, [pointers[1]]);
    let mut projected = Projection::default();
    projected.build(&bindings, &[None]);
    latch(&m, &projected.visible)?;
    assert_eq!(instances.map(|instance| instance[PARTICLE_INST_VISIBLE]), [0, 1, 0]);
    projected.build(&bindings, &[Some(2)]);
    assert_eq!(projected.visible, [pointers[1], pointers[0]]);
    Ok(())
}
