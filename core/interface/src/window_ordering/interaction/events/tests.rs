use super::*;
use eu4_harmony_core_native::test_image::{Image, Object};

/// The fixtures own the backing allocations. Record the sized delete in
/// the first word of each retired event to check owner, size and count.
extern "C" fn release(node: usize, size: usize) -> usize {
    // SAFETY: each test constructs aligned, writable Object nodes and keeps
    // them alive through the call. Nothing else writes that word.
    unsafe { *(node as *mut usize) += size };
    0
}

fn wheel() -> Object {
    Object::new(NODE_SIZE).u32(mouse::KIND, mouse::PRESSED).u32(mouse::BUTTON, 4).i32(DELTA, -1)
}

fn list_of(nodes: &[Object]) -> Object {
    let addr = |n: &Object| n.at() as u64;
    for (index, n) in nodes.iter().enumerate() {
        let previous = index.checked_sub(1).map_or(0, |i| nodes[i].at());
        n.set(PREVIOUS, &previous.to_le_bytes());
        n.set(EVENT_NEXT, &nodes.get(index + 1).map_or(0, addr).to_le_bytes());
    }
    Object::new(list::SIZE).u64(list::HEAD, nodes.first().map_or(0, addr)).u64(list::TAIL, nodes.last().map_or(0, addr)).i32(list::COUNT, nodes.len() as i32)
}

#[test]
fn dispatch_keeps_the_initial_hits_and_rebuilds_on_handoff() {
    let image = Image::new();
    image.function(game_heap::DELETE.rva(), release as *const ());
    let m = image.memory();
    let nodes = [wheel(), wheel(), wheel()];
    let queue = list_of(&nodes);
    let head = queue.at();
    let rebuilt = std::cell::Cell::new(false);
    let mut progress = Progress::default();
    dispatch(
        m,
        head,
        &mut progress,
        |event| {
            assert_eq!(m.ptr(head)?, event);
            if event == nodes[0].at() {
                m.write(event + HANDLED, &u16::MAX.to_le_bytes())?;
                return Ok(Wheel::Scrolled);
            }
            assert!(!rebuilt.get());
            assert_eq!(event, nodes[1].at());
            Ok(Wheel::Pass)
        },
        || {
            assert!(!rebuilt.replace(true));
            assert_eq!(m.ptr(nodes[0].at())?, NODE_SIZE);
            Ok(())
        },
    )
    .unwrap();
    assert!(rebuilt.get());
    assert_eq!(progress, Progress { wheel: 1, scrolled: true, remaining: Remaining::World, ..Progress::default() });
    assert_eq!(m.ptr(head).unwrap(), nodes[1].at());
    assert_eq!(m.ptr(head + list::TAIL).unwrap(), nodes[2].at());
    assert_eq!(m.i32(head + list::COUNT).unwrap(), 2);
    assert_eq!(m.ptr(nodes[1].at() + PREVIOUS).unwrap(), 0);
    assert_eq!(m.ptr(nodes[1].at() + EVENT_NEXT).unwrap(), nodes[2].at());
    assert_eq!(m.ptr(nodes[2].at() + PREVIOUS).unwrap(), nodes[1].at());
    for n in &nodes[1..] {
        assert_eq!(m.ptr(n.at()).unwrap(), 0);
        assert_eq!(m.u16(n.at() + HANDLED).unwrap(), 0);
    }
}

#[test]
fn an_accepted_wheel_at_the_scroll_limit_does_not_reach_the_camera() {
    let image = Image::new();
    image.function(game_heap::DELETE.rva(), release as *const ());
    let m = image.memory();
    let nodes = [wheel(), wheel().i32(DELTA, 1)];
    let queue = list_of(&nodes);
    let mut progress = Progress::default();
    dispatch(
        m,
        queue.at(),
        &mut progress,
        |event| {
            m.write(event + HANDLED, &1u16.to_le_bytes())?;
            Ok(Wheel::Handled)
        },
        || panic!("an unchanged list needs no layout"),
    )
    .unwrap();
    assert_eq!(progress, Progress { wheel: 2, ..Progress::default() });
    assert_eq!(m.ptr(queue.at()).unwrap(), 0);
    assert_eq!(m.ptr(queue.at() + list::TAIL).unwrap(), 0);
    assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 0);
    for n in &nodes {
        assert_eq!(m.ptr(n.at()).unwrap(), NODE_SIZE);
    }
}

#[test]
fn an_error_after_native_acceptance_cannot_replay_the_wheel() {
    let image = Image::new();
    image.function(game_heap::DELETE.rva(), release as *const ());
    let m = image.memory();
    let nodes = [wheel(), wheel()];
    let queue = list_of(&nodes);
    let mut progress = Progress::default();
    let result = dispatch(
        m,
        queue.at(),
        &mut progress,
        |event| {
            m.write(event + HANDLED, &1u16.to_le_bytes())?;
            Err("cannot read bar value".into())
        },
        || Ok(()),
    );
    assert!(result.is_err());
    assert_eq!(progress.wheel, 1);
    assert_eq!(progress.remaining, Remaining::World);
    assert_eq!(m.ptr(nodes[0].at()).unwrap(), NODE_SIZE);
    assert_eq!(m.ptr(queue.at()).unwrap(), nodes[1].at());
    assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 1);
}

#[test]
fn later_pre_dispatch_or_unknown_input_keeps_the_whole_list_in_native_order() {
    let m = Memory { base: 0 };
    for barrier in [
        wheel().u32(mouse::KIND, 4),
        wheel().u32(mouse::KIND, mouse::DOUBLE).u32(mouse::BUTTON, 1),
        wheel().u32(mouse::DEVICE, 3),
        wheel().i32(DELTA, 0),
        wheel().u8(CAPTURE, 1),
        wheel().u8(HANDLED + 1, 1),
        wheel().u8(REMOVED, 1),
    ] {
        let nodes = [wheel(), barrier];
        let queue = list_of(&nodes);
        assert!(matches!(inspect(&m, queue.at()).unwrap(), Batch::Keep(Remaining::World)));
        assert_eq!(m.ptr(queue.at()).unwrap(), nodes[0].at());
    }
}

#[test]
fn protected_lists_and_stale_links_are_not_mutated() {
    let m = Memory { base: 0 };
    let nodes = [wheel(), wheel()];
    let queue = list_of(&nodes);
    for (obj, field) in [(&queue, list::CHANGING), (&queue, list::COUNT), (&queue, list::TAIL), (&nodes[1], PREVIOUS), (&nodes[1], EVENT_NEXT)] {
        let original = m.u8(obj.at() + field).unwrap();
        obj.set(field, &[original ^ 1]);
        assert!(matches!(inspect(&m, queue.at()).unwrap(), Batch::Keep(Remaining::World)));
        obj.set(field, &[original]);
    }
}

#[test]
fn motion_allows_dragging_without_taking_the_maps_input() {
    let m = Memory { base: 0 };
    let motion = || Object::new(NODE_SIZE).u32(mouse::KIND, 1);
    let nodes = [motion(), motion()];
    let queue = list_of(&nodes);
    assert!(matches!(inspect(&m, queue.at()).unwrap(), Batch::Keep(Remaining::Motion)));
    let mixed = [motion(), wheel()];
    let queue = list_of(&mixed);
    assert!(matches!(inspect(&m, queue.at()).unwrap(), Batch::Keep(Remaining::World)));
}

#[test]
fn only_a_known_pass_through_wheel_reaches_the_camera() {
    let m = Memory { base: 0 };
    let nodes = [wheel()];
    let queue = list_of(&nodes);
    for (outcome, expected) in [(Wheel::World, Remaining::World), (Wheel::Pass, Remaining::Camera)] {
        let mut progress = Progress::default();
        dispatch(&m, queue.at(), &mut progress, |_| Ok(outcome), || unreachable!()).unwrap();
        assert_eq!(progress.remaining, expected);
        assert_eq!(m.ptr(queue.at()).unwrap(), nodes[0].at());
        assert_eq!(m.i32(queue.at() + list::COUNT).unwrap(), 1);
    }
}
