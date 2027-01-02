use super::{can_dispatch_paused, prepare_scene_with, DrawingHooks, GameSession, SESSION_ACTIVE_B};
use eu4_harmony_core_native::memory::Memory;
use std::cell::RefCell;

#[test]
fn guarded_metadata_covers_every_installed_crossing() {
    use eu4_harmony_core_native::points::{Action, Place};
    let rvas = super::guarded_crossing_rvas();
    let ranges = super::guarded_crossing_ranges();
    for point in super::meshes::points()
        .into_iter()
        .chain(super::map_dirty::points())
        .chain(super::gui_queue::points())
        .chain(super::scene::points())
        .chain(super::scene::FloatingMapTextQueue::points())
    {
        if matches!(point.action, Action::Keep) {
            continue;
        }
        let Place::Rva(rva) = point.place else { panic!("missing RVA for {}", point.what) };
        let rva = rva as u32;
        assert!(rvas.contains(&rva) || ranges.iter().any(|&(lo, hi)| lo <= rva && rva < hi), "{} ({rva:#x}) missing from crossing guards", point.what);
    }
}

#[test]
fn customization_guards_the_dialog_branches_but_not_the_country_refresh() {
    let ranges = super::guarded_crossing_ranges();
    assert!(ranges.contains(&(0x482bed, 0x482d54)));
    assert!(!ranges.iter().any(|&(lo, hi)| lo <= 0x482d54 && 0x482d54 < hi));
    let entries = super::guarded_crossing_rvas();
    assert!(entries.contains(&0xb0fa40));
    assert!(!entries.contains(&0x481f90));
}

#[test]
fn notice_pause_guards_only_the_displaced_instruction() {
    let ranges = super::guarded_crossing_ranges();
    assert!(ranges.contains(&(0x11bdfb3, 0x11bdfba)));
    assert!(!super::guarded_crossing_rvas().contains(&0x11bdfb3));
    assert!(!ranges.iter().any(|&(lo, hi)| lo <= 0x11bdfba && 0x11bdfba < hi));
}

thread_local! {
    static ORDER: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

// All drawing tests share one checked-address set, whichever runs
// first. The Unicode module installs the editor fit hook used by tooltips.
pub(super) fn declared() -> Vec<super::Point> {
    let mut declared = eu4_harmony_core_native::objects::points();
    declared.extend(eu4_harmony_core_world::points());
    declared.extend(eu4_harmony_core_native::game_string::points());
    declared.extend(eu4_harmony_core_native::game_heap::points());
    declared.extend(super::frame_pacing_points());
    declared.extend(eu4_harmony_core_text::unicode::points());
    declared.extend((super::SPEED_UP.points)());
    declared
}

mod native_state {
    use super::{super::*, declared};
    use eu4_harmony_core_native::test_image::{Image, Object};
    #[test]
    fn same_live_world_rejects_world_swap_return_and_app_quit() {
        eu4_harmony_core_native::points::register_checked(&declared());
        let img = Image::new();
        let m = img.memory();
        let world = Object::new(0x100);
        let idler = Object::new(InGameIdler::RETURN + 8);
        let app = Object::new(APP_PUMP_QUITS.max(APP_QUITS) + 8);
        img.u64(WORLD, world.at() as u64);
        img.u64(APP, app.at() as u64);

        assert!(same_live_world(m, idler.at(), world.at()));
        assert!(!same_live_world(m, idler.at(), 0), "null world_before is not live");
        assert!(!same_live_world(m, idler.at(), world.at() + 8), "replaced world pointer is not live");

        idler.set(InGameIdler::RETURN, &[1]);
        assert!(!same_live_world(m, idler.at(), world.at()), "returning to menu is not live");
        idler.set(InGameIdler::RETURN, &[0]);

        app.set(APP_QUITS, &[1]);
        assert!(!same_live_world(m, idler.at(), world.at()), "app quitting is not live");
        app.set(APP_QUITS, &[0]);

        app.set(APP_PUMP_QUITS, &[1]);
        assert!(!same_live_world(m, idler.at(), world.at()), "pump quitting is not live");
    }

    #[test]
    fn gui_wheel_blocking_and_edit_box_focus_read_native_gui_manager_state() {
        eu4_harmony_core_native::points::register_checked(&declared());
        let img = Image::new();
        let m = img.memory();

        let elem = Object::new(ALLOWS_WHEEL + 8).u8(ALLOWS_WHEEL, 0);
        let edit_box = Object::new(GuiEditBox::LISTENER + GuiEditBox::FOCUSED + 0x200);
        let listener_addr = edit_box.at() + GuiEditBox::LISTENER;
        edit_box.set(GuiEditBox::LISTENER, &(m.at(EDIT_BOX_LISTENER) as u64).to_le_bytes());
        edit_box.set(GuiEditBox::FOCUSED, &[1]);

        let gui_mgr = Object::new(GUI_HOVERED.max(GuiManager::FOCUSED_LISTENER) + 8)
            .u64(GUI_HOVERED, elem.at() as u64)
            .u64(GuiManager::FOCUSED_LISTENER, listener_addr as u64);
        img.u64(GUI_MANAGER, gui_mgr.at() as u64);

        assert!(gui_element_blocks_wheel(m, elem.at()), "hovered element with allows_wheel == 0 must block map zoom");
        elem.set(ALLOWS_WHEEL, &[1]);
        assert!(!gui_element_blocks_wheel(m, elem.at()));

        assert!(gui_edit_box_focused(m), "focused edit-box listener must report keyboard focus");
        edit_box.set(GuiEditBox::FOCUSED, &[0]);
        assert!(!gui_edit_box_focused(m));
    }

    #[test]
    fn event_list_predicates_detect_wheel_and_arrow_nodes_and_bound_cycles() {
        let m = Memory { base: 0 };
        let wheel_node = Object::new(EVENT_NEXT + 8).i32(EVENT_KIND, 0).i32(EVENT_SUBTYPE, 4);
        let arrow_node = Object::new(EVENT_NEXT + 8).u32(0, 0x4000_0050).i32(EVENT_KIND, 1).u64(EVENT_NEXT, wheel_node.at() as u64);
        let head_ptr = Object::new(8).u64(0, arrow_node.at() as u64);

        assert!(event_list_has_wheel(&m, head_ptr.at()));
        assert!(event_list_has_arrow(&m, head_ptr.at()));

        // A non-wheel / non-arrow cyclic node must terminate cleanly via the event traversal bound.
        let cycle = Object::new(EVENT_NEXT + 8).i32(EVENT_KIND, 9).i32(EVENT_SUBTYPE, 0);
        cycle.set(EVENT_NEXT, &(cycle.at() as u64).to_le_bytes());
        let cycle_head = Object::new(8).u64(0, cycle.at() as u64);
        assert!(!event_list_has_wheel(&m, cycle_head.at()));
        assert!(!event_list_has_arrow(&m, cycle_head.at()));
    }

    #[test]
    fn single_player_session_rejects_minimized_windows() {
        eu4_harmony_core_native::points::register_checked(&declared());
        let img = Image::new();
        let m = img.memory();

        let handler = Object::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
        let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
        let world = Object::new(8);
        let app = Object::new(0x400).u64(APP_SESSION, session.at() as u64);
        let idler = Object::new(InGameIdler::RETURN + 8);
        img.u64(WORLD, world.at() as u64);
        img.u64(APP, app.at() as u64);

        assert_eq!(live_single_player_session(m, idler.at()), Some(Session { world: world.at(), session: session.at() }));
        app.set(APP_MINIMIZED, &[1]);
        assert_eq!(live_single_player_session(m, idler.at()), None, "minimized app does not offload");
    }
}

#[test]
fn camera_guards_see_wheel_and_arrow_events_after_a_long_run_of_motion() {
    use super::{event_list_has_arrow, event_list_has_wheel, EVENT_KIND, EVENT_NEXT, EVENT_SUBTYPE};
    use eu4_harmony_core_native::objects::gui::MouseInput;

    use eu4_harmony_core_native::test_image::Object;

    let m = Memory { base: 0 };
    let queue = Object::new(8);
    let events: Vec<_> = (0..300).map(|_| Object::new(EVENT_NEXT + 8).u32(MouseInput::KIND, 1)).collect();
    queue.set(0, &events[0].at().to_le_bytes());
    for pair in events.windows(2) {
        pair[0].set(EVENT_NEXT, &pair[1].at().to_le_bytes());
    }
    assert!(!event_list_has_wheel(&m, queue.at()));
    assert!(!event_list_has_arrow(&m, queue.at()));
    events[298].set(EVENT_SUBTYPE, &4i32.to_le_bytes());
    events[299].set(EVENT_KIND, &1i32.to_le_bytes());
    events[299].set(0, &0x4000_004fu32.to_le_bytes());
    assert!(event_list_has_wheel(&m, queue.at()));
    assert!(event_list_has_arrow(&m, queue.at()));
}

#[test]
fn paused_commands_must_belong_to_the_session_the_native_frame_will_update() {
    use super::{Application, FrameHost, InGameIdler, LiveHost, Session, World, APP, APP_SESSION, MAP_MANAGER, WORLD};
    use eu4_harmony_core_native::test_image::{Image, Object};

    eu4_harmony_core_native::points::register_checked(&declared());
    let image = Image::new();
    let m = image.memory();
    let host = LiveHost { m, orig: None, autosave: None, executed_before_frame: 0 };
    let session = Object::new(GameSession::HELD + 1).u8(SESSION_ACTIVE_B, 1).u32(GameSession::STATE, GameSession::RUNNING);
    let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.at() as u64);
    let idler = Object::new(InGameIdler::APPLICATION + 8).u64(0, m.at(MAP_MANAGER) as u64).u64(InGameIdler::APPLICATION, app.at() as u64);
    app.set(Application::CURRENT_IDLER, &idler.at().to_le_bytes());
    let world = Object::new(World::CLEARING + 1).u64(World::MAP_MANAGER, idler.at() as u64);
    image.u64(APP, app.at() as u64).u64(WORLD, world.at() as u64);
    let player = Session { world: world.at(), session: session.at() };
    let ready = || host.can_dispatch_paused(idler.at(), player);
    assert!(ready());
    assert!(!host.can_dispatch_paused(idler.at(), Session { world: 0, ..player }));
    for (owner, field) in [(&app, APP_SESSION), (&app, Application::CURRENT_IDLER), (&world, World::MAP_MANAGER), (&idler, InGameIdler::APPLICATION)] {
        let original = m.ptr(owner.at() + field).unwrap();
        owner.set(field, &0usize.to_le_bytes());
        assert!(!ready(), "field {field:#x}");
        owner.set(field, &original.to_le_bytes());
        assert!(ready());
    }
    world.set(World::CLEARING, &[1]);
    assert!(!ready());
}

#[test]
fn paused_dispatch_requires_a_local_session_that_can_take_and_run_orders() {
    let m = Memory { base: 0 };
    let mut session = [0u8; GameSession::HELD + 1];
    assert!(!can_dispatch_paused(&m, 0));
    session[SESSION_ACTIVE_B] = 1;
    for state in 0u32..=32 {
        session[GameSession::STATE..][..4].copy_from_slice(&state.to_le_bytes());
        let ready = matches!(state, 2 | 4 | 6 | 14 | 15);
        assert_eq!(can_dispatch_paused(&m, session.as_ptr() as usize), ready, "state {state}");
        for flag in [SESSION_ACTIVE_B, GameSession::STARTING, GameSession::HELD, GameSession::EXECUTING] {
            session[flag] ^= 1;
            assert!(!can_dispatch_paused(&m, session.as_ptr() as usize), "state {state}, flag {flag}");
            session[flag] ^= 1;
        }
    }
}

#[test]
fn prepare_scene_grows_font_pages_before_window_ordering() {
    ORDER.with(|o| o.borrow_mut().clear());
    let hooks = DrawingHooks {
        map_markers_before: || {},
        map_markers_after: || {},
        needs_main_safe_point: || false,
        needs_sim_safe_point: || false,
        sim_safe_point: || {},
        reconcile_extensions: |_| false,
        poll_display_outside: || {},
        after_participants: |world, generation, submit| submit(world, generation),
        interact: |_, _, _| Default::default(),
        reserve_input: |_, _, _| Ok(()),
        close_extension_panels: || {},
        refresh_army_panel: |_, _| {},
        set_selected_army_id: |_| {},
        army_panel_extensions_ready: |_, _| true,
        recheck_input: |_, _| Ok(()),
        missing_color_is_silent: |_| false,
        prepare_autosave: |save| Box::new(save),
        prepare_scene: |_| {
            ORDER.with(|o| o.borrow_mut().push("prepare_scene"));
            Ok(())
        },
        prepare_scene_for_wheel: |_, _| Ok(()),
        hit_list_top_owner: |_| Ok(None),
        hit_list_any_owner_at: |_, _, _| Ok(false),
        managed_tooltip: |_| None,
    };
    prepare_scene_with(|| ORDER.with(|o| o.borrow_mut().push("grow_font_pages")), None, &Memory { base: 0 }).unwrap();
    assert!(ORDER.with(|o| o.borrow().is_empty()), "unwired prepare_scene must be a no-op");
    prepare_scene_with(|| ORDER.with(|o| o.borrow_mut().push("grow_font_pages")), Some(&hooks), &Memory { base: 0 }).unwrap();
    let events = ORDER.with(|o| std::mem::take(&mut *o.borrow_mut()));
    assert_eq!(events, ["grow_font_pages", "prepare_scene"]);
}
#[test]
fn coalesce_mouse_motion_collapses_contiguous_runs_preserves_order_and_guards_iteration() {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;
    let m = Memory { base: 0 };
    let make_node = |kind: i32, action: i32, subtype: i32, xrel: i32, yrel: i32, handled: u16| {
        let n = Object::new(EVENT_NODE_SIZE)
            .i32(EVENT_KIND, kind)
            .i32(EVENT_ACTION, action)
            .i32(EVENT_SUBTYPE, subtype)
            .i32(EVENT_XREL, xrel)
            .i32(EVENT_YREL, yrel);
        n.set(EVENT_HANDLED, &handled.to_le_bytes());
        n
    };
    let link = |nodes: &[&Object]| {
        for (i, node) in nodes.iter().enumerate() {
            let prev = if i == 0 { 0 } else { nodes[i - 1].at() as u64 };
            let next = if i + 1 == nodes.len() { 0 } else { nodes[i + 1].at() as u64 };
            node.set(EVENT_PREV, &prev.to_le_bytes());
            node.set(EVENT_NEXT, &next.to_le_bytes());
        }
        let list = Object::new(0x20);
        list.set(0, &(nodes.first().map_or(0, |n| n.at()) as u64).to_le_bytes());
        list.set(EVENT_LIST_TAIL, &(nodes.last().map_or(0, |n| n.at()) as u64).to_le_bytes());
        list.set(EVENT_LIST_COUNT, &(nodes.len() as i32).to_le_bytes());
        list.set(EVENT_LIST_ITERATING, &[0]);
        list
    };

    // 1. Contiguous runs split by a click and a handled motion node:
    //    [M1, M2, M3, CLICK, M4_HANDLED, M5, M6] -> [M3, CLICK, M4_HANDLED, M6]
    let m1 = make_node(0, 1, 0, 2, -3, 0);
    let m2 = make_node(0, 1, 0, 5, 1, 0);
    let m3 = make_node(0, 1, 0, -1, 4, 0);
    let click = make_node(0, 3, 1, 0, 0, 0);
    let m4_handled = make_node(0, 1, 0, 10, 10, 1);
    let m5 = make_node(0, 1, 0, 7, -2, 0);
    let m6 = make_node(0, 1, 0, 3, 8, 0);
    let list = link(&[&m1, &m2, &m3, &click, &m4_handled, &m5, &m6]);

    let mut freed = Vec::new();
    let dropped = coalesce_mouse_motion_events_with(&m, list.at(), |addr| freed.push(addr));
    assert_eq!(dropped, 3);
    assert_eq!(freed, [m1.at(), m2.at(), m5.at()]);
    assert_eq!(m.ptr(list.at()).unwrap(), m3.at());
    assert_eq!(m.ptr(list.at() + EVENT_LIST_TAIL).unwrap(), m6.at());
    assert_eq!(m.i32(list.at() + EVENT_LIST_COUNT).unwrap(), 4);
    assert_eq!(m.i32(m3.at() + EVENT_XREL).unwrap(), 6);
    assert_eq!(m.i32(m3.at() + EVENT_YREL).unwrap(), 2);
    assert_eq!(m.i32(m6.at() + EVENT_XREL).unwrap(), 10);
    assert_eq!(m.i32(m6.at() + EVENT_YREL).unwrap(), 6);

    // Verify bidirectional links across the surviving nodes.
    let expected = [m3.at(), click.at(), m4_handled.at(), m6.at()];
    let mut forward = Vec::new();
    let mut cur = m.ptr(list.at()).unwrap();
    while cur != 0 {
        forward.push(cur);
        cur = m.ptr(cur + EVENT_NEXT).unwrap();
    }
    assert_eq!(forward, expected);
    let mut backward = Vec::new();
    let mut cur = m.ptr(list.at() + EVENT_LIST_TAIL).unwrap();
    while cur != 0 {
        backward.push(cur);
        cur = m.ptr(cur + EVENT_PREV).unwrap();
    }
    backward.reverse();
    assert_eq!(backward, expected);

    // 2. Re-entrancy guard (`iterating != 0`) leaves the list untouched.
    let a = make_node(0, 1, 0, 1, 1, 0);
    let b = make_node(0, 1, 0, 2, 2, 0);
    let locked = link(&[&a, &b]);
    locked.set(EVENT_LIST_ITERATING, &[1]);
    let mut freed_locked = Vec::new();
    assert_eq!(coalesce_mouse_motion_events_with(&m, locked.at(), |addr| freed_locked.push(addr)), 0);
    assert!(freed_locked.is_empty());
    assert_eq!(m.i32(locked.at() + EVENT_LIST_COUNT).unwrap(), 2);

    // 3. Single motion node is kept untouched.
    let single = make_node(0, 1, 0, 4, -5, 0);
    let single_list = link(&[&single]);
    let mut freed_single = Vec::new();
    assert_eq!(coalesce_mouse_motion_events_with(&m, single_list.at(), |addr| freed_single.push(addr)), 0);
    assert!(freed_single.is_empty());
    assert_eq!(m.i32(single_list.at() + EVENT_LIST_COUNT).unwrap(), 1);

    // 4. Empty list is a safe no-op.
    let empty_list = link(&[]);
    let mut freed_empty = Vec::new();
    assert_eq!(coalesce_mouse_motion_events_with(&m, empty_list.at(), |addr| freed_empty.push(addr)), 0);
    assert!(freed_empty.is_empty());

    // 5. All-motion list collapses to the final node, preserving its (x, y)
    //    and saturating extreme xrel/yrel sums.
    let x1 = make_node(0, 1, 0, i32::MAX, i32::MIN, 0).i32(0x20, 100).i32(0x24, 200);
    let x2 = make_node(0, 1, 0, 5, -5, 0).i32(0x20, 640).i32(0x24, 360);
    let all_motion = link(&[&x1, &x2]);
    let mut freed_all = Vec::new();
    assert_eq!(coalesce_mouse_motion_events_with(&m, all_motion.at(), |addr| freed_all.push(addr)), 1);
    assert_eq!(freed_all, [x1.at()]);
    assert_eq!(m.ptr(all_motion.at()).unwrap(), x2.at());
    assert_eq!(m.ptr(all_motion.at() + EVENT_LIST_TAIL).unwrap(), x2.at());
    assert_eq!(m.i32(all_motion.at() + EVENT_LIST_COUNT).unwrap(), 1);
    assert_eq!(m.i32(x2.at() + 0x20).unwrap(), 640);
    assert_eq!(m.i32(x2.at() + 0x24).unwrap(), 360);
    assert_eq!(m.i32(x2.at() + EVENT_XREL).unwrap(), i32::MAX);
    assert_eq!(m.i32(x2.at() + EVENT_YREL).unwrap(), i32::MIN);

    // 6. Non-coalescable variants (subtype != 0, high byte of u16 handled,
    //    pending_delete != 0) are left untouched.
    let sub_nonzero = make_node(0, 1, 1, 1, 1, 0);
    let hi_handled = make_node(0, 1, 0, 1, 1, 0x0100);
    let pend_del = make_node(0, 1, 0, 1, 1, 0).u8(EVENT_PENDING_DELETE, 1);
    let plain = make_node(0, 1, 0, 1, 1, 0);
    let variants = link(&[&sub_nonzero, &hi_handled, &pend_del, &plain]);
    let mut freed_var = Vec::new();
    assert_eq!(coalesce_mouse_motion_events_with(&m, variants.at(), |addr| freed_var.push(addr)), 0);
    assert!(freed_var.is_empty());

    // 7. Corrupted list invariants (count < 2, tail == node, broken prev)
    //    abort safely without freeing nodes.
    let c1 = make_node(0, 1, 0, 1, 1, 0);
    let c2 = make_node(0, 1, 0, 2, 2, 0);
    let bad_count = link(&[&c1, &c2]);
    bad_count.set(EVENT_LIST_COUNT, &1i32.to_le_bytes());
    let mut freed_bad = Vec::new();
    assert_eq!(coalesce_mouse_motion_events_with(&m, bad_count.at(), |addr| freed_bad.push(addr)), 0);
    assert!(freed_bad.is_empty());

    bad_count.set(EVENT_LIST_COUNT, &2i32.to_le_bytes());
    bad_count.set(EVENT_LIST_TAIL, &(c1.at() as u64).to_le_bytes());
    assert_eq!(coalesce_mouse_motion_events_with(&m, bad_count.at(), |addr| freed_bad.push(addr)), 0);
    assert!(freed_bad.is_empty());

    // 8. Coalescing a 300-node motion backlog collapses the run to one node
    //    ahead of a trailing wheel event.
    let motions: Vec<Object> = (0..300).map(|_| make_node(0, 1, 0, 1, 0, 0)).collect();
    let wheel = make_node(0, 3, 4, 0, 0, 0);
    let mut refs: Vec<&Object> = motions.iter().collect();
    refs.push(&wheel);
    let backlog = link(&refs);
    let mut freed_backlog = Vec::new();
    assert_eq!(coalesce_mouse_motion_events_with(&m, backlog.at(), |addr| freed_backlog.push(addr)), 299);
    assert_eq!(m.i32(backlog.at() + EVENT_LIST_COUNT).unwrap(), 2);
    assert!(event_list_has_wheel(&m, backlog.at()), "coalesced list preserves trailing wheel event");
}

#[test]
fn live_single_player_idler_covers_pre_bootstrap_construction_and_excludes_menus_and_non_local_handlers() {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    let image = Image::new();
    let m = image.memory();
    let handler = Object::new(0x10).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
    let remote_handler = Object::new(0x10).u64(0, 0xcafe_babe);
    let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
    let idler = Object::new(InGameIdler::RETURN + 1).u64(0, m.at(MAP_MANAGER) as u64);
    let frontend = Object::new(0x40).u64(0, 0xdead_beef);
    let app = Object::new(APP_SESSION + 8).u64(Application::CURRENT_IDLER, idler.at() as u64).u64(APP_SESSION, session.at() as u64).u8(APP_MINIMIZED, 1);
    // Leave WORLD null to prove main-thread gating never dereferences globals::WORLD.
    image.u64(APP, app.at() as u64).u64(WORLD, 0);

    // Single-player CInGameIdler during 0x81af10 (even while minimized and before bootstrap).
    assert_eq!(live_single_player_idler_with(m), Some(idler.at()));

    // Main menu CFrontend must never be treated as an ordered in-game idler.
    app.set(Application::CURRENT_IDLER, &(frontend.at() as u64).to_le_bytes());
    assert_eq!(live_single_player_idler_with(m), None);
    app.set(Application::CURRENT_IDLER, &(idler.at() as u64).to_le_bytes());
    assert_eq!(live_single_player_idler_with(m), Some(idler.at()));

    session.set(SESSION_HANDLER, &(remote_handler.at() as u64).to_le_bytes());
    assert_eq!(live_single_player_idler_with(m), None);
    session.set(SESSION_HANDLER, &(handler.at() as u64).to_le_bytes());

    // Returning idler rejects single-player idler resolution.
    idler.set(InGameIdler::RETURN, &[1]);
    assert_eq!(live_single_player_idler_with(m), None);
    idler.set(InGameIdler::RETURN, &[0]);
    assert_eq!(live_single_player_idler_with(m), Some(idler.at()));
}
