use super::*;
use crate::drawing::publication::{OrderedInputReport, SimulationCompletion, SimulationWork};
use crate::drawing::{SESSION_ACTIVE_A, SESSION_ACTIVE_B};
use eu4_harmony_core_native::{
    objects::campaign::Tag,
    test_image::{Image, Object},
};
use panels::{GuiPassGuard, PauseSnapshot, Revision, SessionId, TicketOutcome, Viewer};

pub(super) const PLAYER: Tag = Tag(0x0100_0001_0041_5246);

pub(super) fn local_idler() -> Object {
    Object::new(InGameIdler::SELECTION + 8)
        .points_to(InGameIdler::APPLICATION, Object::new(APP_SESSION + 8).points_to(APP_SESSION, Object::new(SESSION_ACTIVE_A.max(SESSION_ACTIVE_B) + 1)))
}

#[test]
fn single_player_speed_does_not_require_either_host_flag() {
    let image = Image::new();
    let m = image.memory();
    let idler = local_idler();
    assert!(local_session(m, IdlerId::from_addr(idler.at())).is_some());
    let session = m.ptr(m.ptr(idler.at() + InGameIdler::APPLICATION).unwrap() + APP_SESSION).unwrap();
    m.write(session + SESSION_ACTIVE_A, &[1]).unwrap();
    assert!(local_session(m, IdlerId::from_addr(idler.at())).is_some());
    m.write(session + SESSION_ACTIVE_B, &[1]).unwrap();
    assert!(local_session(m, IdlerId::from_addr(idler.at())).is_some());
    idler.set(InGameIdler::MULTIPLAYER, &[1]);
    assert!(local_session(m, IdlerId::from_addr(idler.at())).is_none());
}

pub(super) fn publish(time: PublishedTime) {
    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(PLAYER)).unwrap();
    bus.publish_initial(Revision::new(1), |b| {
        b.set_player(panels::PublishedPlayerState { session_sender: PLAYER, actor_country: Some(PLAYER), ..Default::default() })?;
        b.set_time(time)?;
        Ok(())
    })
    .unwrap();
}

fn speed_input(dir: SpeedStepDirection) -> InputPayload {
    InputPayload::Command { binding: panels::BindingLifetime::NONE, command: OrderedCommand::ChangeSpeed(dir) }
}

pub(super) fn check_batch(expected: &[PauseInput], time: PublishedTime) {
    check_payloads(&expected.iter().copied().map(InputPayload::Pause).collect::<Vec<_>>(), time);
}

pub(super) fn check_payloads(expected: &[InputPayload], time: PublishedTime) {
    let bus = world_executor();
    bus.test_sync_scene();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(mut task) = dispatch.work else { panic!() };
    assert_eq!(task.inputs.len(), expected.len());
    let input_reports = task
        .inputs
        .iter()
        .zip(expected)
        .map(|(item, op)| {
            assert_eq!(item.payload, *op);
            if matches!(op, InputPayload::Command { .. }) {
                OrderedInputReport::CommandPosted { ticket: item.ticket, postponements: 0, settled: Some(TicketOutcome::Executed) }
            } else {
                OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }
            }
        })
        .collect();
    task.build.as_mut().unwrap().builder().set_time(time).unwrap();
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
}

#[test]
fn initial_paused_publication_accepts_both_speed_keys_and_clamps_rapid_steps() {
    let _guard = panels::test_publication_lock();
    publish(PublishedTime { pause: PauseSnapshot { player_paused: true, ..Default::default() }, ..Default::default() });
    assert_eq!(world_executor().acquire().unwrap().root().revision, Revision::new(1));
    let image = Image::new();
    let m = image.memory();
    use eu4_harmony_core_native::{objects::application, points::register_checked};
    use std::cell::Cell;
    thread_local! { static CLICKS:Cell<usize>=const{Cell::new(0)}; }
    extern "C" fn lookup(_: usize, key: usize, _: usize) -> usize {
        usize::from(unsafe { std::ffi::CStr::from_ptr(key as *const std::ffi::c_char) }.to_bytes() == b"click")
    }
    extern "C" fn play(_: usize, sound: usize, _: usize, _: f32, _: f32) {
        CLICKS.set(CLICKS.get() + sound);
    }
    register_checked(&crate::drawing::tests::declared());
    CLICKS.set(0);
    let app = Object::new(0x350).points_to(0x348, Object::new(8).u64(0, 1));
    image
        .u64(application::globals::APP, app.at() as u64)
        .function(crate::drawing::audio::LOOK_UP_SOUND.rva(), lookup as *const ())
        .function(crate::drawing::audio::PLAY_SOUND, play as *const ());
    let idler = local_idler();
    let session = m.ptr(m.ptr(idler.at() + InGameIdler::APPLICATION).unwrap() + APP_SESSION).unwrap();
    m.write(session + SESSION_ACTIVE_A, &[0, 0]).unwrap();
    let expected: Vec<_> =
        [SpeedStepDirection::Faster, SpeedStepDirection::Slower].into_iter().flat_map(|dir| std::iter::repeat_n(speed_input(dir), 5)).collect();
    {
        let _pass = GuiPassGuard::enter(m, None);
        for control in [TimeControl::Faster, TimeControl::Slower] {
            for _ in 0..5 {
                assert!(control.shortcut(m, IdlerId::from_addr(idler.at())));
            }
        }
    }
    assert_eq!(CLICKS.get(), 10);
    check_payloads(&expected, PublishedTime::default());
    drop(GuiPassGuard::enter(m, None));
    assert!(PENDING.lock().unwrap().inputs.is_empty());
}

#[test]
fn menu_blocks_shortcuts_and_window_pause_resumes_before_the_next_toggle() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let menu = Object::new(GuiWindow::OPEN + 1).u8(GuiWindow::OPEN, 1);
    let idler = local_idler().u64(InGameIdler::MENU, menu.at() as u64);
    let toggle = || TimeControl::Toggle.shortcut(m, IdlerId::from_addr(idler.at()));
    assert!(!toggle());
    publish(PublishedTime { pause: PauseSnapshot { player_paused: false, ordered_window_holds: 0, native_window_holds: 2 }, ..Default::default() });
    assert!(toggle());
    assert!(TimeControl::Faster.shortcut(m, IdlerId::from_addr(idler.at())));
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);
    menu.set(GuiWindow::OPEN, &[0]);
    for _ in 0..3 {
        assert!(toggle());
    }
    check_batch(&[PauseInput::ResumeAll, PauseInput::SetPlayerPaused(true), PauseInput::ResumeAll], PublishedTime::default());
    drop(GuiPassGuard::enter(m, None));
    assert!(toggle());
    check_batch(&[PauseInput::SetPlayerPaused(true)], PublishedTime::default());
}

#[test]
fn speed_keys_follow_the_pinned_policy_even_when_the_date_has_not_changed() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let bus = world_executor();
    let mut time = PublishedTime::default();
    time.permissions.can_change = false;
    publish(time);
    let faster = || enqueue(TimeControl::Faster, bus.capture_press(panels::BindingLifetime::NONE).unwrap());
    {
        let _pass = GuiPassGuard::enter(image.memory(), None);
        bus.publish_initial(Revision::new(2), |b| {
            b.set_time(PublishedTime::default())?;
            Ok(())
        })
        .unwrap();
        assert_eq!(faster(), Err(Refusal::Expired));
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    }
    let _pass = GuiPassGuard::enter(image.memory(), None);
    assert!(faster().is_ok());
}

#[test]
fn switching_viewers_drops_predictions_even_when_the_country_returns() {
    let _guard = panels::test_publication_lock();
    publish(PublishedTime::default());
    let bus = world_executor();
    let faster = || enqueue(TimeControl::Faster, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
    faster();
    bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0047_4e45)));
    bus.switch_viewer(true, Viewer::Player(PLAYER));
    bus.publish_initial(Revision::new(2), |b| {
        b.set_time(PublishedTime::default())?;
        Ok(())
    })
    .unwrap();
    faster();
    check_payloads(&[speed_input(SpeedStepDirection::Faster)], PublishedTime::default());
}

#[test]
fn time_shortcuts_pass_through_before_install_and_are_consumed_after_revocation() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let idler = local_idler();
    let bus = world_executor();
    let dropped = || {
        assert!(panels::uses_ordered_inputs());
        assert!(panels::ordered_root().is_none());
        assert!(panels::uses_ordered_inputs());
        for control in [TimeControl::Toggle, TimeControl::Faster, TimeControl::Slower] {
            assert!(control.shortcut(image.memory(), IdlerId::from_addr(idler.at())));
        }
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    };
    assert!(!panels::uses_ordered_inputs());
    assert!(!TimeControl::Toggle.shortcut(image.memory(), IdlerId::from_addr(idler.at())));
    publish(PublishedTime::default());
    let _pass = GuiPassGuard::enter(image.memory(), None);
    bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0047_4e45)));
    dropped();
}

#[test]
fn off_main_window_releases_retire_the_shared_prediction_on_settlement() {
    let _guard = panels::test_publication_lock();
    publish(PublishedTime::default());
    let id = std::thread::spawn(|| {
        let id = reserve().unwrap();
        release(id).unwrap();
        id
    })
    .join()
    .unwrap();
    check_batch(&[PauseInput::ReleaseWindowHold(id)], PublishedTime::default());
    let image = Image::new();
    drop(GuiPassGuard::enter(image.memory(), None));
    let pending = PENDING.lock().unwrap();
    assert!(pending.inputs.is_empty() && pending.holds.is_empty());
}

#[test]
fn acquiring_the_new_speed_before_draining_its_receipt_does_not_step_twice() {
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    let speed = |n| PublishedTime { speed: GameSpeedStep::new(n), ..Default::default() };
    publish(speed(1));
    let ticket = enqueue(TimeControl::Faster, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
    let earlier = bus.take_events();
    check_payloads(&[speed_input(SpeedStepDirection::Faster)], speed(2));
    earlier.acknowledge();
    let lease = bus.acquire().unwrap();
    assert_eq!(lease.time().speed_settled_through, Some(ticket));
    assert_eq!(PENDING.lock().unwrap().inputs[0].ticket, ticket);
    assert_eq!(expected_control_state(lease.root(), lease.time()).speed, GameSpeedStep::new(2));
}

#[test]
fn a_published_window_release_stays_released_before_its_receipt_arrives() {
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    publish(PublishedTime::default());
    let id = reserve().unwrap();
    release(id).unwrap();
    check_batch(&[PauseInput::ReleaseWindowHold(id)], PublishedTime::default());
    let lease = bus.acquire().unwrap();
    assert!(PENDING.lock().unwrap().holds.contains(&id));
    assert!(!expected_control_state(lease.root(), lease.time()).pause.is_paused());
}

#[test]
fn settled_speed_overrides_prediction_until_the_gui_sees_the_new_revision() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let bus = world_executor();
    let speed = |n| PublishedTime { speed: GameSpeedStep::new(n), ..Default::default() };
    publish(speed(2));
    let faster = || enqueue(TimeControl::Faster, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
    let first = faster();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert_eq!(batch.inputs[0].payload, speed_input(SpeedStepDirection::Faster));
    bus.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            input_reports: vec![OrderedInputReport::CommandPosted { ticket: first, postponements: 0, settled: None }],
            ..Default::default()
        },
    );
    bus.note_world_dirty(Revision::new(2));
    assert!(bus.settle_posted_ticket(first, TicketOutcome::Executed, Some(GameSpeedStep::new(1))));
    let applied = bus.active_context().unwrap().revision;
    assert_eq!(applied, Revision::new(2));
    let second = {
        let _pass = GuiPassGuard::enter(image.memory(), None);
        assert_eq!(bus.acquire().unwrap().time().speed, GameSpeedStep::new(2));
        assert_eq!(PENDING.lock().unwrap().settled.speed, Some((applied, GameSpeedStep::new(1))));
        faster()
    };
    bus.publish_initial(applied, |b| {
        b.set_time(speed(1))?;
        Ok(())
    })
    .unwrap();
    {
        let _pass = GuiPassGuard::enter(image.memory(), None);
        let pending = PENDING.lock().unwrap();
        assert_eq!(pending.inputs.len(), 1);
        assert_eq!(pending.inputs[0].ticket, second);
        assert!(pending.settled.speed.is_none());
        assert_eq!(pending.expected(ControlState::from(&speed(1))).speed, GameSpeedStep::new(2));
    }
    check_payloads(&[speed_input(SpeedStepDirection::Faster)], speed(2));
    drop(GuiPassGuard::enter(image.memory(), None));
    assert!(PENDING.lock().unwrap().inputs.is_empty());
}

#[test]
fn a_thousand_settlements_share_one_prediction_while_the_publication_lags() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let bus = world_executor();
    publish(PublishedTime::default());
    let mut expected = ControlState::from(&PublishedTime::default());
    for i in 0..1000 {
        let control = [TimeControl::Faster, TimeControl::Toggle, TimeControl::Slower, TimeControl::Toggle][i % 4];
        let ticket = enqueue(control, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
        bus.test_sync_scene();
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        let outcome = if i % 3 == 0 { TicketOutcome::ExecutedDisplayDropped } else { TicketOutcome::Executed };
        let report = if control == TimeControl::Toggle {
            let pause = if expected.pause.is_paused() { PauseInput::ResumeAll } else { PauseInput::SetPlayerPaused(true) };
            assert_eq!(batch.inputs[0].payload, InputPayload::Pause(pause));
            OrderedInputReport::Settled { ticket, outcome }
        } else {
            let dir = if control == TimeControl::Faster { SpeedStepDirection::Faster } else { SpeedStepDirection::Slower };
            assert_eq!(batch.inputs[0].payload, speed_input(dir));
            OrderedInputReport::CommandPosted { ticket, postponements: 0, settled: None }
        };
        bus.complete_simulation(dispatch.token, SimulationCompletion { input_reports: vec![report], ..Default::default() });
        if control != TimeControl::Toggle {
            bus.note_world_dirty(bus.active_context().unwrap().revision.next());
            assert!(bus.settle_posted_ticket(ticket, outcome, None));
        }
        let _pass = GuiPassGuard::enter(image.memory(), None);
        let publication = bus.acquire().unwrap();
        assert_eq!(publication.root().revision, Revision::new(1));
        expected.speed = GameSpeedStep::new(u8::from(i % 4 < 2));
        expected.pause.player_paused = matches!(i % 4, 1 | 2);
        let pending = PENDING.lock().unwrap();
        assert!(pending.inputs.is_empty());
        let actual = pending.expected(ControlState::from(publication.time()));
        assert_eq!(actual.speed, expected.speed);
        assert_eq!(actual.pause, expected.pause);
    }
}

#[test]
fn releasing_an_ordered_hold_keeps_the_native_pause_before_and_after_settlement() {
    for settle_first in [false, true] {
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let bus = world_executor();
        publish(PublishedTime { pause: PauseSnapshot { native_window_holds: 1, ..Default::default() }, ..Default::default() });
        let id = reserve().unwrap();
        release(id).unwrap();
        let mut expected = vec![PauseInput::ReleaseWindowHold(id)];
        if settle_first {
            crate::drawing::sim_loop::dispatch_test_inputs(image.memory(), |_| {});
            drop(GuiPassGuard::enter(image.memory(), None));
            assert!(PENDING.lock().unwrap().inputs.is_empty());
            expected.clear();
        }
        assert_eq!(bus.acquire().unwrap().root().revision, Revision::new(1));
        enqueue(TimeControl::Toggle, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
        expected.push(PauseInput::ResumeAll);
        check_batch(&expected, PublishedTime::default());
    }
}

#[test]
fn native_resume_supersedes_executed_pause_before_the_gui_drains_its_receipt() {
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    publish(PublishedTime::default());
    let toggle = || enqueue(TimeControl::Toggle, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
    let first = toggle();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(prefix) = dispatch.work else { panic!() };
    assert_eq!(prefix.inputs[0].payload, InputPayload::Pause(PauseInput::SetPlayerPaused(true)));
    assert!(bus.apply_dispatched_pause(first, |_| true));
    bus.native_resume();
    bus.complete_simulation(
        dispatch.token,
        SimulationCompletion { input_reports: vec![OrderedInputReport::Settled { ticket: first, outcome: TicketOutcome::Executed }], ..Default::default() },
    );
    assert_eq!(bus.resume_state().native_resumed_after_ticket, Some(first));
    assert_eq!(PENDING.lock().unwrap().inputs.len(), 1);
    toggle();
    check_batch(&[PauseInput::SetPlayerPaused(true)], PublishedTime::default());
}

#[test]
fn native_resume_preserves_queued_pauses_after_the_last_executed_ticket() {
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    publish(PublishedTime::default());
    let press = || bus.capture_press(panels::BindingLifetime::NONE).unwrap();
    let first = enqueue(TimeControl::Toggle, press()).unwrap();
    check_batch(&[PauseInput::SetPlayerPaused(true)], PublishedTime::default());
    let queued = enqueue(TimeControl::Toggle, press()).unwrap();
    bus.native_resume();
    assert_eq!(bus.resume_state().native_resumed_after_ticket, Some(first));
    assert!(queued > first);
    enqueue(TimeControl::Toggle, press()).unwrap();
    enqueue(TimeControl::Faster, press()).unwrap();
    check_payloads(
        &[InputPayload::Pause(PauseInput::ResumeAll), InputPayload::Pause(PauseInput::SetPlayerPaused(true)), speed_input(SpeedStepDirection::Faster)],
        PublishedTime::default(),
    );
}

#[test]
fn a_later_speed_receipt_does_not_extend_a_settled_resume() {
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    publish(PublishedTime { pause: PauseSnapshot { player_paused: true, ..Default::default() }, ..Default::default() });
    let press = || bus.capture_press(panels::BindingLifetime::NONE).unwrap();
    let resume = enqueue(TimeControl::Toggle, press()).unwrap();
    let speed = enqueue(TimeControl::Faster, press()).unwrap();
    settled(resume, TicketOutcome::Executed, Some(Revision::new(2)), None);
    settled(speed, TicketOutcome::Executed, Some(Revision::new(3)), None);
    let mut root = bus.acquire().unwrap().root();
    root.revision = Revision::new(2);
    let mut pending = PENDING.lock().unwrap();
    pending.update(root);
    let mut time = ControlState::from(&PublishedTime::default());
    time.pause.native_window_holds = 1;
    let predicted = pending.expected(time);
    assert_eq!(predicted.pause, time.pause);
    assert_eq!(predicted.speed, GameSpeedStep::new(1));
}

#[test]
fn native_resume_retires_an_open_window_before_the_next_space() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let bus = world_executor();
    publish(PublishedTime::default());
    let id = reserve().unwrap();
    bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let idler = local_idler();
    let _pass = GuiPassGuard::enter(image.memory(), None);
    assert_eq!(bus.acquire().unwrap().time().pause.active_window_holds(), 1);
    bus.native_resume();
    assert_eq!(bus.cleared_window_hold_watermark(), id.get());
    assert_eq!(bus.resume_state().native_resumed_through, Some(Revision::new(1)));
    assert_eq!(bus.active_context().unwrap().revision, Revision::new(2));
    assert_eq!(bus.acquire().unwrap().root().revision, Revision::new(1));
    assert!(TimeControl::Toggle.shortcut(image.memory(), IdlerId::from_addr(idler.at())));
    assert!(PENDING.lock().unwrap().holds.is_empty());
    check_batch(&[PauseInput::SetPlayerPaused(true)], PublishedTime::default());
    bus.load_world(true, SessionId::FIRST, Viewer::Player(PLAYER)).unwrap();
    assert_eq!(bus.cleared_window_hold_watermark(), 0);
    assert_eq!(bus.resume_state().native_resumed_through, None);
}

#[test]
fn locked_resume_is_refused_and_timeline_toggle_stays_native_on_all_frames() {
    use crate::drawing::world::ExplicitAccess;
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let bus = world_executor();
    let mut time = PublishedTime::default();
    time.pause.player_paused = true;
    time.permissions.unpause_allowed = false;
    publish(time);
    let idler = local_idler();
    let toggle = || TimeControl::Toggle.shortcut(image.memory(), IdlerId::from_addr(idler.at()));
    assert!(toggle());
    assert_eq!(bus.pending_input_count(), 0);
    idler.set(InGameIdler::MODE, &TIMELINE.to_le_bytes());
    assert!(!toggle());
    let ExplicitAccess::Normal { lease: _lease, .. } = bus.acquire_normal() else { panic!() };
    assert!(!toggle());
    assert_eq!(bus.pending_input_count(), 0);
}

#[test]
fn a_later_release_cannot_hide_a_native_pause_in_an_intermediate_publication() {
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    publish(PublishedTime { pause: PauseSnapshot { player_paused: true, ..Default::default() }, ..Default::default() });
    let toggle = || enqueue(TimeControl::Toggle, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
    toggle();
    check_batch(&[PauseInput::ResumeAll], PublishedTime::default());
    let image = Image::new();
    let r1 = bus.active_context().unwrap().revision;
    let r2 = r1.next();
    bus.publish_initial(r2, |b| {
        b.set_time(PublishedTime { pause: PauseSnapshot { native_window_holds: 1, ..Default::default() }, ..Default::default() })?;
        Ok(())
    })
    .unwrap();
    let id = reserve().unwrap();
    release(id).unwrap();
    crate::drawing::sim_loop::dispatch_test_inputs(image.memory(), |_| {});
    let r3 = bus.active_context().unwrap().revision;
    assert!(r3 > r2);
    let _pass = GuiPassGuard::enter(image.memory(), None);
    {
        let pending = PENDING.lock().unwrap();
        assert_eq!(pending.settled.resumed_revision, None);
        assert_eq!(pending.settled.released, Some((r3, 1)));
        assert_eq!(pending.expected(ControlState::from(bus.acquire().unwrap().time())).pause.native_window_holds, 1);
    }
    toggle();
    check_batch(&[PauseInput::ResumeAll], PublishedTime::default());
}

#[test]
fn full_executor_and_prediction_capacity_retain_shortcuts_in_order() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let idler = local_idler();
    publish(PublishedTime::default());
    let bus = world_executor();
    let shortcut = || TimeControl::Toggle.try_shortcut(image.memory(), IdlerId::from_addr(idler.at()));
    for _ in 0..panels::MAX_ORDERED_INPUTS {
        assert_eq!(shortcut(), Ok(true));
    }
    let refused = bus.metrics().refused_full_inputs;
    assert_eq!(shortcut(), Ok(true));
    assert_eq!(bus.metrics().refused_full_inputs, refused + 1);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert!(bus.metrics().pending_ordered_inputs < panels::MAX_ORDERED_INPUTS);
    panels::GuiInputs::retry(image.memory(), idler.at());
    for _ in 1..panels::MAX_INPUT_BATCH_PREFIX {
        assert_eq!(shortcut(), Ok(true));
    }
    assert_eq!(shortcut(), Ok(true));
    assert!(panels::GuiInputs::pending_serial().is_some());
    assert_eq!(bus.metrics().refused_full_inputs, refused + 2);
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
}

#[test]
fn settled_pause_cannot_acknowledge_an_earlier_posted_speed_change() {
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    let old = PublishedTime { speed: GameSpeedStep::new(2), ..Default::default() };
    publish(old.clone());
    let press = || bus.capture_press(panels::BindingLifetime::NONE).unwrap();
    let speed = enqueue(TimeControl::Faster, press()).unwrap();
    let pause = enqueue(TimeControl::Toggle, press()).unwrap();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(mut task) = dispatch.work else { panic!() };
    assert_eq!(task.inputs[0].payload, speed_input(SpeedStepDirection::Faster));
    assert_eq!(task.inputs[1].payload, InputPayload::Pause(PauseInput::SetPlayerPaused(true)));
    task.build.as_mut().unwrap().builder().set_time(old).unwrap();
    let input_reports = vec![
        OrderedInputReport::CommandPosted { ticket: speed, postponements: 0, settled: None },
        OrderedInputReport::Settled { ticket: pause, outcome: TicketOutcome::Executed },
    ];
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
    let lease = bus.acquire().unwrap();
    assert_eq!(lease.time().pause_settled_through, Some(pause));
    assert_eq!(lease.time().speed_settled_through, None);
    assert!(lease.time().pause.player_paused);
    let expected = expected_control_state(lease.root(), lease.time());
    assert!(expected.pause.player_paused);
    assert_eq!(expected.speed, GameSpeedStep::new(3));
}

#[test]
fn a_refused_speed_and_viewer_revocation_cannot_skip_a_posted_speed() {
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    publish(PublishedTime::default());
    let faster = || enqueue(TimeControl::Faster, bus.capture_press(panels::BindingLifetime::NONE).unwrap()).unwrap();
    let posted = faster();
    let refused = faster();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    let input_reports = vec![
        OrderedInputReport::CommandPosted { ticket: posted, postponements: 0, settled: None },
        OrderedInputReport::RefusedBeforePost { ticket: refused, outcome: TicketOutcome::Rejected },
    ];
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
    assert!(bus.acquire().unwrap().time().speed_settled_through < Some(posted));
    let revoked = faster();
    let ctx = bus.switch_viewer(true, Viewer::Observe { session_sender: PLAYER, country_in_view: None }).unwrap();
    bus.publish_initial(ctx.revision, |_| Ok(())).unwrap();
    assert!(bus.acquire().unwrap().time().speed_settled_through < Some(posted));
    assert!(bus.settle_posted_ticket(posted, TicketOutcome::Executed, Some(GameSpeedStep::new(2))));
    bus.publish_initial(ctx.revision.next(), |_| Ok(())).unwrap();
    assert_eq!(bus.acquire().unwrap().time().speed_settled_through, Some(revoked));
}

#[test]
fn deferred_time_shortcuts_retry_in_order_and_expire_on_menu_or_reset() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let menu = Object::new(GuiWindow::OPEN + 1);
    let storage = local_idler().u64(InGameIdler::MENU, menu.at() as u64);
    let idler = IdlerId::from_addr(storage.at());
    publish(PublishedTime::default());
    let bus = world_executor();
    let slots = bus.saturate_events();
    assert!(TimeControl::Faster.shortcut(m, idler));
    assert!(TimeControl::Toggle.shortcut(m, idler));
    panels::GuiInputs::retry(m, idler.addr());
    assert!(panels::GuiInputs::pending_serial().is_some());
    bus.release_events(slots);
    panels::GuiInputs::retry(m, idler.addr());
    check_payloads(&[speed_input(SpeedStepDirection::Faster), InputPayload::Pause(PauseInput::SetPlayerPaused(true))], PublishedTime::default());
    let slots = bus.saturate_events();
    for _ in 0..panels::MAX_ORDERED_INPUTS {
        assert!(TimeControl::Slower.shortcut(m, idler));
    }
    assert_eq!(TimeControl::Slower.try_shortcut(m, idler), Err(TimeShortcutRefusal::Full));
    menu.set(GuiWindow::OPEN, &[1]);
    panels::GuiInputs::retry(m, idler.addr());
    assert!(panels::GuiInputs::pending_serial().is_none());
    menu.set(GuiWindow::OPEN, &[0]);
    assert!(TimeControl::Toggle.shortcut(m, idler));
    bus.release_events(slots);
    bus.reset_world(true);
    assert!(panels::GuiInputs::pending_serial().is_none());
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
}

#[test]
fn shortcuts_wait_for_the_first_publication_of_their_own_viewer() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let storage = local_idler();
    let idler = IdlerId::from_addr(storage.at());
    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(PLAYER)).unwrap();
    let stale = TimeControl::Toggle;
    assert!(stale.shortcut(m, idler));
    bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0047_4e45))).unwrap();
    bus.switch_viewer(true, Viewer::Player(PLAYER)).unwrap();
    {
        let _pass = GuiPassGuard::enter(m, None);
        for control in [TimeControl::Toggle, TimeControl::Faster, TimeControl::Slower] {
            assert!(control.shortcut(m, idler));
        }
        panels::GuiInputs::retry(m, idler.addr());
        assert_eq!(bus.pending_input_count(), 0);
    }
    bus.note_world_dirty(Revision::new(1));
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!() };
    task.build.builder().set_time(PublishedTime::default()).unwrap();
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    panels::GuiInputs::retry(m, idler.addr());
    assert_eq!(bus.pending_input_count(), 3);
    check_payloads(
        &[InputPayload::Pause(PauseInput::SetPlayerPaused(true)), speed_input(SpeedStepDirection::Faster), speed_input(SpeedStepDirection::Slower)],
        PublishedTime::default(),
    );
}
