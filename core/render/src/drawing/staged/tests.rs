use super::*;
use std::time::Duration;

#[derive(Default)]
struct MockSubs {
    fail_scene: bool,
    fail_frame: bool,
    fail_snapshot: bool,
    stale: bool,
    world_changed: bool,
    flag_error: bool,
    flag_change: bool,
    panel_change: bool,
    alert_change: bool,
    submissions: usize,
    fail_submit: bool,
    retire_on_capture: Option<Arc<Publication>>,
    retire_on_panels: Option<Arc<Publication>>,
    retire_on_flags: Option<Arc<Publication>>,
    retire_on_submit: Option<Arc<Publication>>,
    retire_on_follow: Option<Arc<Publication>>,
    camera_changed: bool,
    display_dirty: bool,
    reentrant_reuse_probe: Option<(usize, bool)>,
    reentrant_reuse_results: Vec<bool>,
    events: Vec<&'static str>,
}

impl PresentationSubs for MockSubs {
    fn prepare_scene(&mut self) -> Result<()> {
        self.events.push("prepare_scene");
        if self.fail_scene {
            Err("scene error".into())
        } else {
            Ok(())
        }
    }
    fn update_tooltips(&mut self, _: usize) -> SceneInput {
        self.events.push("update_tooltips");
        SceneInput::default()
    }
    fn prepare_frame(&mut self, _: usize, done: &mut Completed) -> Result<()> {
        self.events.push("prepare_frame");
        if self.fail_frame {
            *done = Completed::Colors;
            Err("frame error".into())
        } else {
            *done = Completed::Names;
            Ok(())
        }
    }
    fn capture_scene(&mut self, _: &mut Draft, repaint: bool) -> Result<()> {
        self.events.push(if repaint { "repaint" } else { "capture_scene" });
        self.stale = false;
        if let Some(frames) = self.retire_on_capture.take() {
            frames.clear();
            frames.commit(frames.begin(0x101).unwrap()).unwrap();
        }
        if self.fail_snapshot {
            Err("snapshot error".into())
        } else {
            Ok(())
        }
    }
    fn prepare_panels(&mut self, draft: &Draft) -> Result<panels::Panels> {
        self.events.push("prepare_panels");
        if let Some(frames) = self.retire_on_panels.take() {
            frames.clear();
            frames.commit(frames.begin(draft.idler).unwrap()).unwrap();
        }
        Ok(Default::default())
    }
    fn same_panels(&mut self, _: &Frame) -> bool {
        !self.panel_change
    }
    fn capture_flags(&mut self, _: &mut Draft) -> Result<()> {
        self.events.push("capture_flags");
        if let Some(frames) = self.retire_on_flags.take() {
            frames.clear();
            frames.commit(frames.begin(0x100).unwrap()).unwrap();
        }
        if self.flag_error {
            Err("bad country table".into())
        } else {
            Ok(())
        }
    }
    fn same_flags(&mut self, _: &Frame) -> Result<bool> {
        Ok(!self.flag_change)
    }
    fn capture_alerts(&mut self, _: &Draft) -> AlertTooltips {
        self.events.push("capture_alerts");
        AlertTooltips::default()
    }
    fn same_alerts(&mut self, _: &Frame) -> bool {
        !self.alert_change
    }
    fn same_world(&self, draft: &Draft) -> bool {
        !self.world_changed && draft.origin.is_none_or(|origin| origin.state == eu4_harmony_core_native::speed_up::world_state_seq())
    }
    fn discard_interface(&mut self) {
        self.events.push("discard_interface");
    }
    fn superseded(&self) -> Option<&'static str> {
        self.stale.then_some("map labels")
    }
    fn submit(&mut self, _: &Frame) -> Result<()> {
        self.submissions += 1;
        if self.fail_submit {
            return Err("device unavailable".into());
        }
        if let Some(frames) = self.retire_on_submit.take() {
            frames.clear();
        }
        Ok(())
    }
    fn flush_unpublished(&mut self) {
        self.events.push("flush_unpublished");
    }
    fn take_icons(&mut self, _: usize) -> icons::Snapshot {
        self.events.push("icons_prepared");
        icons::Snapshot::default()
    }
    fn notify_frame_prepared(&mut self) {
        self.events.push("notify_prepared");
    }
    fn mark_tooltip_before_draw(&mut self, updated: bool) {
        self.events.push(if updated { "tooltip_before_draw:true" } else { "tooltip_before_draw:false" });
    }
    fn clear_tooltip(&mut self) {
        self.events.push("clear_tooltip");
    }
    fn reset_tooltip(&mut self) {
        self.events.push("reset_tooltip");
    }
    fn clear_snapshot(&mut self) {
        self.events.push("clear_snapshot");
    }
    fn invalidate_device_snapshot(&mut self) {
        self.events.push("invalidate_device_snapshot");
    }
    fn discard_placing_icons(&mut self) {
        self.events.push("discard_placing_icons");
    }
    fn clear_all_icons(&mut self) {
        self.events.push("clear_all_icons");
    }
    fn draw_inline_native(&mut self, _: usize) {
        self.events.push(if completed(Completed::Names) {
            "draw_after_prefix"
        } else if completed(Completed::Colors) {
            assert!(!completed(Completed::Passes));
            "draw_after_colors"
        } else {
            "draw_inline"
        });
    }
    fn follow_camera(&mut self, _: &Frame) -> bool {
        if let Some(frames) = self.retire_on_follow.take() {
            frames.clear();
        }
        self.events.push("follow_camera");
        self.camera_changed
    }
    fn step_display_followers(&mut self, _: &Frame) -> bool {
        self.events.push("step_display");
        self.display_dirty
    }
    fn draw_prepared_native(&mut self, _: &Frame, _: f32, _: bool) -> Result<()> {
        self.events.push("draw_prepared");
        if let Some((graphics, other_camera)) = self.reentrant_reuse_probe {
            self.reentrant_reuse_results.push(can_reuse_gui_lists(graphics, other_camera));
        }
        Ok(())
    }
    fn reset_slides(&mut self) {
        self.events.push("reset_slides");
    }
    fn reset_animations(&mut self) {
        self.events.push("reset_animations");
    }
}

#[test]
fn wall_clock_dt_tracks_unclamped_and_clamped_deltas_with_floor_and_cap() {
    let t0 = Instant::now();
    let mut plain = WallClockDt::new(0.0, 0.1);
    assert_eq!(plain.take_unclamped(t0), None);
    let mut total = 0.0_f32;
    for step in [7u64, 14, 21, 28, 35, 41, 48] {
        total += plain.take_unclamped(t0 + Duration::from_millis(step)).expect("delta after seed");
    }
    assert!((total - 0.048).abs() < 1e-5, "expected 0.048 s wall time, got {total}");
    assert_eq!(plain.take_clamped(t0 + Duration::from_millis(400)), Some(0.1));
    plain.reset();
    assert_eq!(plain.take_unclamped(t0 + Duration::from_millis(407)), None);

    // Slide clock floors immediate native updates to min_dt so clamped slides finish.
    let mut slide = WallClockDt::new(1e-4, 0.1);
    assert_eq!(slide.take_unclamped(t0), None);
    let t1 = t0 + Duration::from_millis(7);
    assert!((slide.take_unclamped(t1).unwrap() - 0.007).abs() < 0.001);
    assert_eq!(slide.take_clamped(t1), Some(1e-4));
    assert_eq!(slide.take_clamped(t1 + Duration::from_millis(500)), Some(0.1));
}

#[test]
fn staging_success_failure_fallback_and_full_reset_preserve_order_and_clear_snapshot() {
    let frames = Publication::default();
    let mut subs = MockSubs::default();

    assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    assert!(frames.acquire(0x100, false).is_none());
    assert_eq!(subs.events, ["prepare_scene", "update_tooltips", "prepare_frame", "capture_scene", "icons_prepared", "tooltip_before_draw:true"]);
    subs.events.clear();
    let initial = seal_with(&frames, &mut subs, 0x100).unwrap();
    assert_eq!(subs.events, ["prepare_panels", "capture_flags", "capture_alerts", "notify_prepared"]);
    let repeated = frames.acquire(0x100, false).unwrap();
    assert!(Arc::ptr_eq(&initial.data, &repeated.data));
    assert!(frames.acquire(0x101, false).is_none());
    assert!(frames.acquire(0x100, false).is_some());
    assert!(frames.acquire(0x100, true).is_none());

    // Failure in prepare_frame triggers inline fallback, including `clear_snapshot`.
    subs.events.clear();
    subs.fail_frame = true;
    assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    assert!(!frames.active());
    assert_eq!(
        subs.events,
        [
            "prepare_scene",
            "update_tooltips",
            "prepare_frame",
            "tooltip_before_draw:true",
            "clear_tooltip",
            "clear_snapshot",
            "discard_placing_icons",
            "draw_after_colors"
        ]
    );

    subs.fail_frame = false;
    assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    subs.fail_snapshot = true;
    subs.events.clear();
    assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    assert!(!frames.active());
    assert!(subs.events.contains(&"clear_snapshot"));
    assert!(!subs.events.contains(&"notify_prepared"));
    assert_eq!(subs.events.last(), Some(&"draw_after_prefix"));
    assert!(subs.events.contains(&"tooltip_before_draw:true"));
    assert!(!completed(Completed::Colors));
    subs.events.clear();
    assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, false));
    assert_eq!(subs.events, ["tooltip_before_draw:false", "clear_tooltip", "clear_snapshot", "discard_placing_icons", "draw_inline"]);

    // Full reset clears every staged artifact and resets both clocks on main.
    subs.events.clear();
    let mut cam_reset = false;
    reset_all_with(&frames, &mut subs, true, || cam_reset = true);
    assert!(cam_reset);
    assert_eq!(subs.events, ["clear_all_icons", "reset_tooltip", "invalidate_device_snapshot", "reset_slides", "reset_animations"]);
}

#[test]
fn another_handoff_revokes_a_native_hover() {
    let frames = Publication::default();
    let mut subs = MockSubs::default();
    let (hit, usable) = tooltip::Retained::test_presentation();
    let mut draft = frames.begin(0x100).unwrap();
    draft.input.hover = Some(hit);
    let scene = frames.commit(draft).unwrap();
    let hover = scene.data.input.hover.as_ref().unwrap();
    reconcile_command_frame_with(&frames, &mut subs, false);
    assert!(frames.valid(&scene));
    assert!(!usable(hover));
}

#[test]
fn a_real_input_revision_survives_both_handoffs_but_the_next_world_write_revokes_them() {
    use crate::drawing::{Application, InGameIdler, World, APP, APP_SESSION, LOCAL_HANDLER_VTABLE, MAP_MANAGER, SESSION_HANDLER, WORLD};
    use eu4_harmony_core_native::{
        speed_up,
        test_image::{Image, Object},
    };
    eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    let m = image.memory();
    let handler = Object::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
    let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
    let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.at() as u64);
    let idler = Object::new(InGameIdler::RETURN + 8).u64(0, m.at(MAP_MANAGER) as u64).u64(InGameIdler::APPLICATION, app.at() as u64);
    app.set(Application::CURRENT_IDLER, &idler.at().to_le_bytes());
    let world = Object::new(World::CLEARING + 1).u64(World::MAP_MANAGER, idler.at() as u64);
    image.u64(APP, app.at() as u64).u64(WORLD, world.at() as u64);
    let frames = Publication::default();
    let mut draft = frames.begin(idler.at()).unwrap();
    draft.origin = Some(Origin::read(m, idler.at()).unwrap());
    let initial = frames.commit(draft).unwrap();
    let mut subs = MockSubs::default();
    for navigation_changed in [false, true] {
        let ui = speed_up::ui_state_seq();
        speed_up::note_discrete_input();
        assert_ne!(ui, speed_up::ui_state_seq());
        assert!(initial.data.origin == Origin::read(m, idler.at()));
        reconcile_command_frame_with(&frames, &mut subs, navigation_changed);
        assert!(Arc::ptr_eq(&initial.data.world, &frames.current().unwrap().data.world));
    }
    speed_up::note_world_state_changed();
    assert!(initial.data.origin != Origin::read(m, idler.at()));
    reconcile_command_frame_with(&frames, &mut subs, true);
    assert!(!frames.active());
}

#[test]
fn a_rejection_or_interface_refresh_allows_long_batches_on_the_same_world() {
    // Each draw acquires a scene lease against the shared executor.
    let _guard = panels::test_publication_lock();
    for layer in ["rejected", "input", "alerts", "panels"] {
        let frames = Publication::default();
        let mut subs = MockSubs::default();
        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        let initial = seal_with(&frames, &mut subs, 0x100).unwrap();
        subs.events.clear();
        subs.alert_change = layer == "alerts";
        subs.panel_change = layer == "panels";
        let navigation_changed = layer == "input";
        reconcile_command_frame_with(&frames, &mut subs, navigation_changed);
        let next = frames.acquire(0x100, false).unwrap();
        assert!(Arc::ptr_eq(&initial.data.world, &next.data.world));
        if layer == "rejected" {
            assert!(frames.valid(&initial));
            assert!(subs.events.is_empty());
        } else {
            assert!(!frames.valid(&initial));
            assert_ne!(initial.data.sequence, next.data.sequence);
            assert!(Arc::ptr_eq(&initial.data.world, &next.data.world));
            assert!(interact_with(&frames, &initial, |_| panic!("old input")).is_none());
        }
        subs.camera_changed = true;
        let reuse = GuiReuseState::new();
        for _ in 0..128 {
            let display = frames.acquire(0x100, false).unwrap();
            assert!(Arc::ptr_eq(&next.data, &display.data));
            draw_prepared_with(&frames, &reuse, &mut subs, &display, 0.016, true).unwrap();
        }
        assert_eq!(subs.submissions, 128);
        assert_eq!(subs.events.iter().filter(|&&event| event == "follow_camera").count(), 128);
        assert!(!subs.events.contains(&"capture_scene"));
    }
}

#[test]
fn gui_refresh_cannot_commit_or_revoke_a_replacement_at_the_same_address() {
    for step in ["panels", "flags"] {
        let frames = Arc::new(Publication::default());
        let mut subs = MockSubs::default();
        let initial = frames.commit(frames.begin(0x100).unwrap()).unwrap();
        if step == "panels" {
            subs.retire_on_panels = Some(frames.clone());
        } else {
            subs.retire_on_flags = Some(frames.clone());
        }
        reconcile_command_frame_with(&frames, &mut subs, true);
        assert!(!frames.valid(&initial));
        let replacement = frames.acquire(0x100, false).unwrap();
        assert!(!Arc::ptr_eq(&initial.data.world, &replacement.data.world));
        assert!(!subs.events.contains(&"capture_alerts"));
        assert!(!subs.events.contains(&"clear_snapshot"));
        assert!(!subs.events.contains(&"flush_unpublished"));
    }
}

#[test]
fn command_only_turns_keep_the_previous_publication_or_retire_it_before_flushing() {
    let frames = Publication::default();
    let mut subs = MockSubs::default();
    reconcile_command_frame_with(&frames, &mut subs, false);
    assert_eq!(subs.events, ["flush_unpublished"]);
    for layer in ["flags", "unstaged", "world", "map", "lists"] {
        subs = MockSubs::default();
        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        let initial = seal_with(&frames, &mut subs, 0x100).unwrap();
        subs.events.clear();
        reconcile_command_frame_with(&frames, &mut subs, false);
        assert!(subs.events.is_empty());
        assert!(frames.valid(&initial));
        subs.flag_change = layer == "flags";
        subs.world_changed = layer == "world";
        subs.fail_scene = layer == "lists";
        subs.stale = layer == "map";
        if layer == "unstaged" {
            retire_unstaged_with(&frames, &mut subs);
        } else {
            reconcile_command_frame_with(&frames, &mut subs, true);
        }
        assert!(subs.events.ends_with(&["clear_snapshot", "flush_unpublished"]));
        assert!(!subs.events.contains(&"capture_alerts"));
        assert!(draw_prepared_with(&frames, &GuiReuseState::new(), &mut subs, &initial, 0., true).is_err());
        assert_eq!(subs.submissions, 0);
        assert!(!frames.active());
    }
}

#[test]
fn a_draft_cannot_be_retagged_at_seal_and_a_pure_refresh_keeps_the_map() {
    use crate::drawing::publication::{world_executor, Revision, SessionId, Viewer};
    use eu4_harmony_core_world::Tag;
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    let viewer = Viewer::Player(Tag(0x0100_0001_0041_5246));
    bus.install_world(true, SessionId::FIRST, viewer).unwrap();
    let publish = |revision| bus.publish_initial(Revision::new(revision), |_| Ok(())).unwrap();
    let frames = Publication::default();
    let mut subs = MockSubs::default();
    let root = publish(1);
    assert!(stage_or_fallback_with(&frames, &mut subs, 6, true));
    let first = seal_with(&frames, &mut subs, 6).unwrap();
    let source = first.data.source.unwrap();
    assert_eq!(publish(1), root);
    assert_ne!(bus.acquire().unwrap().sequence(), source.publication);
    draw_prepared_with(&frames, &GuiReuseState::new(), &mut subs, &first, 0., true).unwrap();
    assert!(frames.matching(6, root, source.device).is_some());
    let next = publish(2);
    assert!(frames.matching(6, next, source.device).is_none());
    assert!(draw_prepared_with(&frames, &GuiReuseState::new(), &mut subs, &first, 0., true).is_err());
    assert!(stage_or_fallback_with(&frames, &mut subs, 6, true));
    bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0042_4148))).unwrap();
    bus.switch_viewer(true, viewer).unwrap();
    assert_ne!(publish(2).viewer_serial, next.viewer_serial);
    assert!(seal_with(&frames, &mut subs, 6).is_none());
    assert!(!frames.active());
}

#[test]
fn callback_repaint_never_replays_native_requests_and_failed_seal_yields_one_inline_draw() {
    let frames = Publication::default();
    let mut subs = MockSubs::default();
    assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    subs.events.clear();
    subs.stale = true;
    let first = seal_with(&frames, &mut subs, 0x100).unwrap();
    assert!(subs.events.contains(&"repaint"));
    assert!(!subs.events.contains(&"prepare_frame"));
    assert!(seal_with(&frames, &mut subs, 0x100).is_none());
    assert!(frames.valid(&first));
    assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    subs.flag_error = true;
    assert!(seal_with(&frames, &mut subs, 0x100).is_none());
    assert!(!frames.active());
    assert_eq!(subs.events.last(), Some(&"flush_unpublished"));
    assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    assert_eq!(subs.events.last(), Some(&"draw_inline"));
    subs.flag_error = false;
    assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    assert!(seal_with(&frames, &mut subs, 0x100).is_some());
}

#[test]
fn a_reset_while_preparing_panels_stops_capture_even_at_the_same_address() {
    let frames = Arc::new(Publication::default());
    let mut subs = MockSubs { retire_on_panels: Some(frames.clone()), ..MockSubs::default() };
    assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    subs.events.clear();
    assert!(seal_with(&frames, &mut subs, 0x100).is_none());
    assert_eq!(subs.events, ["prepare_panels"]);
    assert_eq!(frames.current().unwrap().idler(), 0x100);
}

#[test]
fn a_reset_while_capturing_flags_cannot_read_alerts_or_revoke_a_new_frame_at_the_same_address() {
    let frames = Arc::new(Publication::default());
    let mut subs = MockSubs { retire_on_flags: Some(frames.clone()), ..MockSubs::default() };
    assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
    subs.events.clear();
    assert!(seal_with(&frames, &mut subs, 0x100).is_none());
    assert_eq!(subs.events, ["prepare_panels", "capture_flags"]);
    assert_eq!(frames.current().unwrap().idler(), 0x100);
}

#[test]
fn local_input_borrows_one_publication_and_cannot_authorize_a_replaced_scene() {
    let frames = Publication::default();
    let frame = frames.commit(frames.begin(3).unwrap()).unwrap();
    let progress = Progress { wheel: 1, ..Progress::default() };
    assert!(!flags::input_active());
    let result = interact_with(&frames, &frame, |input| {
        assert!(flags::input_active());
        assert!(std::ptr::eq(input, &frame.data.input));
        assert!(input_active_with(&frames, 3, input));
        assert!(!input_active_with(&frames, 4, input));
        progress
    });
    assert_eq!(result, Some(progress));
    assert!(!flags::input_active());
    assert!(!input_active_with(&frames, 3, &frame.data.input));
    let replaced = interact_with(&frames, &frame, |input| {
        frames.clear();
        frames.commit(frames.begin(3).unwrap()).unwrap();
        assert!(!input_active_with(&frames, 3, input));
        progress
    });
    assert_eq!(replaced, None);
    assert!(!flags::input_active());
    assert!(interact_with(&frames, &frame, |_| panic!("stale input")).is_none());
    let current = frames.current().unwrap();
    assert_eq!(interact_with(&frames, &current, |_| progress), Some(progress));
}

#[test]
fn a_capture_interrupted_by_a_new_idler_cannot_reclaim_icons_or_draw_the_retired_idler_inline() {
    let frames = Arc::new(Publication::default());
    for fail_snapshot in [true, false] {
        let mut subs = MockSubs { fail_snapshot, retire_on_capture: Some(frames.clone()), ..MockSubs::default() };
        assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        assert_eq!(subs.events.last(), Some(&"capture_scene"));
        assert_eq!(frames.current().unwrap().idler(), 0x101);
    }
}

#[test]
fn a_capped_frame_never_draws_and_a_failed_upload_requires_one_inline_recovery() {
    let frames = Publication::default();
    let mut subs = MockSubs::default();
    let frame = frames.commit(frames.begin(3).unwrap()).unwrap();
    finish_uploads_with(&frames, &mut subs, &frame);
    assert!(frames.valid(&frame));
    assert_eq!(subs.submissions, 1);
    assert!(subs.events.is_empty());

    subs.fail_submit = true;
    let next = frames.commit(frames.begin(3).unwrap()).unwrap();
    finish_uploads_with(&frames, &mut subs, &next);
    assert!(!frames.active());
    assert_eq!(subs.submissions, 2);
    assert_eq!(subs.events, ["clear_snapshot"]);
    subs.fail_submit = false;
    assert!(!stage_or_fallback_with(&frames, &mut subs, 3, true));
    assert_eq!(subs.events.last(), Some(&"draw_inline"));
    assert!(stage_or_fallback_with(&frames, &mut subs, 3, true));
    assert!(seal_with(&frames, &mut subs, 3).is_some());
}

#[test]
fn native_resource_revocation_during_upload_or_positioning_prevents_draw() {
    let frames = Arc::new(Publication::default());
    let mut subs = MockSubs::default();
    for (upload, is_display) in [(true, true), (false, false), (false, true)] {
        let frame = frames.commit(frames.begin(3).unwrap()).unwrap();
        if upload {
            subs.retire_on_submit = Some(frames.clone());
        } else {
            subs.retire_on_follow = Some(frames.clone());
        }
        assert!(draw_prepared_with(&frames, &GuiReuseState::new(), &mut subs, &frame, 0.1, is_display).is_err());
        assert!(!subs.events.contains(&"draw_prepared"));
    }
    assert_eq!(subs.events, ["follow_camera", "follow_camera"]);
}

#[test]
fn draw_prepared_manages_gui_reuse_and_display_dirty_invalidation() {
    let _lock = panels::test_publication_lock();
    let frames = Publication::default();
    let mut subs = MockSubs { reentrant_reuse_probe: Some((0x10, false)), ..MockSubs::default() };
    let frame = frames.commit(frames.begin(0x200).unwrap()).unwrap();

    // Native frame (`is_display = false`) does not step GUI followers, invalidates
    // GUI reuse, and allows `0x8183b0` to re-enter `can_reuse_gui_lists`
    // on the thread-local `GUI_REUSE` without borrowing conflicts.
    GUI_REUSE.with(|reuse| {
        draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.016, false).unwrap();
    });
    assert_eq!(subs.events, ["follow_camera", "draw_prepared"]);
    assert_eq!(subs.reentrant_reuse_results, [false]);
    // Outside a prepared draw, `can_reuse_gui_lists` reports false.
    assert!(!can_reuse_gui_lists(0x10, false));

    // Clean GUI frame steps followers; re-entrant `can_reuse_gui_lists`
    // matches the walked `(graphics, seq, epoch, other_camera)` tuple.
    subs.events.clear();
    subs.display_dirty = false;
    GUI_REUSE.with(|reuse| {
        draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.007, true).unwrap();
    });
    assert_eq!(subs.events, ["follow_camera", "step_display", "draw_prepared"]);
    assert_eq!(subs.reentrant_reuse_results, [false, true]);

    // Reprojecting windows invalidates reuse but must not skip the
    // display turn's visual clocks, even on the same publication.
    subs.events.clear();
    subs.camera_changed = true;
    GUI_REUSE.with(|reuse| {
        draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.007, true).unwrap();
    });
    assert_eq!(subs.events, ["follow_camera", "step_display", "draw_prepared"]);
    assert_eq!(subs.reentrant_reuse_results, [false, true, false]);
    subs.camera_changed = false;

    // Switching camera invalidates reuse for that draw; dirty GUI resets it.
    subs.reentrant_reuse_probe = Some((0x10, true));
    GUI_REUSE.with(|reuse| {
        draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.007, true).unwrap();
    });
    assert_eq!(subs.reentrant_reuse_results, [false, true, false, false]);

    subs.display_dirty = true;
    GUI_REUSE.with(|reuse| {
        draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.007, true).unwrap();
    });
    assert_eq!(subs.reentrant_reuse_results, [false, true, false, false, false]);
}

#[test]
fn camera_clock_smooths_alternating_frame_intervals_conserves_wall_time_and_handles_edges() {
    let mut clock = CameraClockDt::new();
    let mut t = Instant::now();
    // First step seeds timestamp; callers use native dt or DEFAULT_FIRST_CAMERA_DT (GUI).
    assert_eq!(clock.take_step(t), None);
    // Zero / sub-millisecond elapsed time returns MIN_CAMERA_DT without recording into samples.
    assert_eq!(clock.take_step(t), Some(MIN_CAMERA_DT));

    // Feed alternating 7 ms / 13 ms frames: once filled, the
    // 8-frame rolling mean holds steady at ~10 ms instead of oscillating 2x.
    let mut steady = Vec::new();
    for i in 0..16 {
        t += Duration::from_millis(if i % 2 == 0 { 13 } else { 7 });
        let dt = clock.take_step(t).unwrap();
        if i >= CAMERA_DT_WINDOW {
            steady.push(dt);
        }
    }
    for dt in steady {
        assert!((dt - 0.010).abs() < 0.0005, "expected ~10 ms steady dt, got {dt}");
    }

    // Back-to-back sub-millisecond step after a full window returns MIN_CAMERA_DT
    // instead of double-stepping a full 10 ms period.
    t += Duration::from_micros(200);
    assert_eq!(clock.take_step(t), Some(MIN_CAMERA_DT));

    // A single 80 ms hitch is spread smoothly over the 8-frame window (~18.8 ms)
    // rather than jerking 80 ms or distorting drag velocity to 11x.
    t += Duration::from_millis(80);
    let after_hitch = clock.take_step(t).unwrap();
    assert!(after_hitch > 0.015 && after_hitch < 0.025, "expected smoothed hitch dt, got {after_hitch}");

    // Long discontinuity (> 250 ms, e.g. alt-tab / crossing hold-back) resets
    // history and returns None instead of pushing 0.1 s into the window.
    t += Duration::from_millis(500);
    assert_eq!(clock.take_step(t), None);
    t += Duration::from_millis(7);
    let resumed = clock.take_step(t).unwrap();
    assert!((resumed - 0.007).abs() < 0.0005, "post-discontinuity sample must start fresh, got {resumed}");

    // Periodic longer interval every eight frames (20 ms + seven 7 ms intervals = 69 ms).
    // rolling mean conserves exact 1.0x wall time without downward bias.
    clock.reset();
    assert_eq!(clock.take_step(t), None);
    let mut cycle_sum = 0.0f32;
    for cycle in 0..2 {
        for frame in 0..CAMERA_DT_WINDOW {
            t += Duration::from_millis(if frame == 0 { 20 } else { 7 });
            let dt = clock.take_step(t).unwrap();
            if cycle == 1 {
                cycle_sum += dt;
            }
        }
    }
    assert!((cycle_sum - 0.069).abs() < 0.001, "expected exact 69 ms wall time conservation, got {cycle_sum}");
}

#[test]
fn retiring_a_stale_display_draw_allows_the_next_native_frame_to_stage_instead_of_forcing_inline() {
    let frames = Publication::default();
    let frame = frames.commit(frames.begin(0x100).unwrap()).unwrap();
    let mut subs = MockSubs { fail_submit: true, ..Default::default() };
    assert!(!with_frame(&frames, &mut subs, &frame, true, |s| s.submit(&frame)));
    assert!(!frames.active());
    assert!(frames.begin(0x100).is_some(), "GUI retirement must not set retry_inline");

    let native_frame = frames.commit(frames.begin(0x100).unwrap()).unwrap();
    assert!(!with_frame(&frames, &mut subs, &native_frame, false, |s| s.submit(&native_frame)));
    assert!(frames.begin(0x100).is_none(), "native prepared draw failure still triggers one inline recovery");

    let _lock = panels::test_publication_lock();
    crate::drawing::WORLD_EXECUTOR
        .install_world(true, crate::drawing::publication::SessionId::FIRST, crate::drawing::publication::Viewer::Player(eu4_harmony_core_world::Tag(1)))
        .unwrap();
    assert!(panels::uses_ordered_inputs());
    let ordered_frames = Publication::default();
    let ordered_frame = ordered_frames.commit(ordered_frames.begin(0x100).unwrap()).unwrap();
    assert!(!with_frame(&ordered_frames, &mut subs, &ordered_frame, false, |s| s.submit(&ordered_frame)));
    assert!(ordered_frames.begin(0x100).is_some(), "ordered three-thread mode must never wedge Publication::begin on retry_inline");
    crate::drawing::WORLD_EXECUTOR.reset_world(true);
}
