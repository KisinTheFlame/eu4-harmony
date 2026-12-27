//! Cases that exercise the simulation dispatcher and drawing switch.
#[cfg(feature = "dev")]
use super::{actions, SPEED_UP};
use super::{
    panels::*,
    publication::{world_executor, SimulationCompletion, SimulationWork},
};
#[cfg(feature = "dev")]
use eu4_harmony_core_native::{hooks::Call, speed_up};
use eu4_harmony_core_native::{memory::Memory, objects::campaign::Tag};
#[cfg(feature = "dev")]
use std::sync::atomic::Ordering;

mod sliders;
const ACTOR: Tag = Tag(0x0100_0001_0041_5246);

#[test]
fn reentrant_gui_retry_keeps_the_original_serial_ahead_of_later_submissions() {
    let _guard = test_publication_lock();
    let bus = world_executor();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
    let input =
        || OrderedInput::new(next_input_serial(), root.session, root.incarnation, root.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(false)));
    let first = input();
    let second = input();
    let third = input();
    let expected = [first.serial, second.serial, third.serial];
    let retry = first.clone();
    let slots = bus.saturate_events();
    let result = GuiInputs::submit(
        root,
        first.serial,
        || {
            assert!(bus.has_pending_ordered_or_deferred_session());
            assert_eq!(GuiInputs::batch(root, vec![second]), Ok(Admission::Deferred));
            bus.submit(first)
        },
        move |_, _, _| {
            assert!(bus.has_pending_ordered_or_deferred_session());
            bus.submit(retry.clone()).map(drop)
        },
    );
    assert_eq!(result, Ok(Admission::Deferred));
    bus.release_events(slots);
    bus.submit(third).unwrap();
    assert!(!bus.sim_active());
    GuiInputs::retry(&Memory { base: 0 }, 0);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert!(batch.inputs.iter().map(|item| item.serial).eq(expected));
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
}

#[cfg(feature = "dev")]
#[test]
fn game_path_leaves_gui_providers_commands_and_observed_calls_to_the_game() {
    use eu4_harmony_core_native::{hooks::HookFrame, points::Action as Operation, test_image::Image};
    const CHILD: &str = "EU4_HARMONY_GUI_REFERENCE_TEST";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"), "{output:?}");
        return;
    }
    extern "C" fn original() -> usize {
        4321
    }
    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    eu4_harmony_core_native::memory::set_memory(*m);

    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    assert!(uses_ordered_inputs());
    // Use the isolated process to exercise the real trampoline in both roles.
    let open = points().into_iter().find(|p| p.what == "country page array").unwrap();
    let Operation::Replace { with, original: slot } = open.action else { panic!() };
    slot.store(original as *const () as usize, Ordering::Release);
    assert_eq!(m.call(with, &[0]), Ok(4321));
    eu4_harmony_core_base::set_sim_thread(eu4_harmony_core_base::thread_id());
    crate::drawing::PACING.set_on(true);
    crate::drawing::set_sim_in_job_for_test(true);
    assert_eq!(m.call(with, &[0]), Ok(0));
    crate::drawing::set_sim_in_job_for_test(false);
    crate::drawing::PACING.set_on(false);
    eu4_harmony_core_base::set_sim_thread(0);
    crate::drawing::set_disable_sim_offload(true);
    assert!(!uses_ordered_inputs());
    assert!(!TimeControl::Toggle.shortcut(m, IdlerId::from_addr(0)));
    crate::drawing::set_disable_sim_offload(false);
    speed_up::init(&[&[&SPEED_UP]], &["all".into()], &[]).unwrap();
    assert!(speed_up::game_path(&SPEED_UP));
    assert!(!uses_ordered_inputs());
    let mut replacements = 0;
    let mut expected_replacements = 0;
    let mut observed = 0;
    let mut expected_observed = 0;
    let other = actions::points()
        .into_iter()
        .filter(|p| {
            matches!(
                p.what,
                "click an event option"
                    | "take a decision"
                    | "increase game speed"
                    | "decrease game speed"
                    | "toggle the player pause"
                    | "keep the published pause banners"
            )
        })
        .chain(crate::drawing::tooltip::points().into_iter().filter(|p| matches!(p.action, Operation::Replace { .. })));
    for point in points().into_iter().chain(super::interaction::map_points()).chain(other) {
        match point.action {
            Operation::Replace { with, original: slot } => {
                expected_replacements += 1;
                slot.store(original as *const () as usize, Ordering::Release);
                assert_eq!(m.call(with, &[0; 6]), Ok(4321), "{}", point.what);
                replacements += 1;
            }
            Operation::Observe { before, after, .. } => {
                for handler in before.into_iter().chain(after) {
                    expected_observed += 1;
                    handler(&mut Call::new(&mut HookFrame::new(&[0, 0]), *m));
                    observed += 1;
                }
            }
            _ => {}
        }
    }
    // Include the country pages, mechanic windows, panels, and their native handlers.
    assert!(replacements >= 168);
    assert_eq!(replacements, expected_replacements);
    assert!(observed >= 4);
    assert_eq!(observed, expected_observed);
    assert_eq!(scripted_window_replacements(), 0);
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    assert_eq!(bus.metrics().tracked_demands, 0);
}

#[cfg(feature = "dev")]
#[test]
fn game_path_does_not_open_demands() {
    use crate::drawing::{
        panels,
        publication::{Revision, SessionId, Viewer},
        SPEED_UP,
    };
    use eu4_harmony_core_native::{speed_up, test_image::Image};
    const CHILD: &str = "EU4_HARMONY_BUILDER_PATH_TEST";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"), "{output:?}");
        return;
    }
    let _lock = panels::test_publication_lock();
    let bus = panels::world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
    bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    assert!(panels::uses_ordered_inputs());
    speed_up::init(&[&[&SPEED_UP]], &["all".into()], &[]).unwrap();
    assert!(speed_up::game_path(&SPEED_UP));
    assert!(!panels::uses_ordered_inputs());
    assert!(panels::builders::reproject(Image::new().memory(), 1, &bus.acquire().unwrap(), &|| true));
    assert_eq!(bus.metrics().tracked_demands, 0);
}

#[test]
fn both_hover_paths_take_the_bound_row_before_its_control_name() {
    use crate::drawing::{
        panels,
        publication::{PublishedOutliner, Revision},
        tooltip::assert_projected_hover,
    };
    use crate::input::GuiPos;
    use eu4_harmony_core_native::{
        objects::{campaign::Tag, gui::classes, GuiButton, InGameIdler},
        test_image::{Image, Object},
    };
    let _guard = panels::test_publication_lock();
    eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    let m = image.memory();
    let idler = Object::new(InGameIdler::SELECTION + 8);
    let button = Object::new(GuiButton::KEY + 8).u64(0, m.at(classes::BUTTON) as u64);
    let bus = world_executor();
    bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap();
    let row = outliner::fixture::province_row(183);

    let root = bus
        .publish_initial(Revision::new(1), |b| {
            b.set_panels(None, Some(Box::new(PublishedOutliner::for_test(row))))?;
            Ok(())
        })
        .unwrap();
    let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
    outliner::fixture::bind(button.at(), root);
    assert_projected_hover(m, button.at(), TooltipContent { main: b"Siege".to_vec(), delayed: Vec::new(), flags: [0; 4], position: GuiPos::new(0, 0) });
    outliner::fixture::rebind();
    assert_eq!(panels::snapshot_hover(m, panels::DisplayedObjectId::from_addr(button.at())).unwrap(), panels::SnapshotHover::Dismiss);
    outliner::fixture::clear();
}

#[test]
fn named_button_sound_waits_for_the_active_voice() {
    use crate::drawing::{
        animations::APP_SERVICES,
        audio::{ACTIVE_VOICE, LOOK_UP_SOUND, PLAY_SOUND},
    };
    use eu4_harmony_core_native::{
        objects::application,
        points::register_checked,
        test_image::{Image, Object},
    };
    use std::cell::Cell;
    thread_local! {
        static VOICE_ACTIVE: Cell<bool> = const { Cell::new(false) };
        static PLAYED_COUNT: Cell<usize> = const { Cell::new(0) };
    }
    extern "C" fn lookup_sound(_system: usize, name_ptr: usize, flag: u8) -> usize {
        let text = unsafe { std::ffi::CStr::from_ptr(name_ptr as *const std::ffi::c_char) }.to_bytes();
        assert_eq!(text, b"war_taxes");
        assert_eq!(flag, 1);
        0xdead_beef
    }
    extern "C" fn active_voice(sound: usize) -> u8 {
        assert_eq!(sound, 0xdead_beef);
        u8::from(VOICE_ACTIVE.get())
    }
    extern "C" fn play_sound(_system: usize, sound: usize, flags: u32, volume: f32, pan: f32) {
        assert_eq!(sound, 0xdead_beef);
        assert_eq!(flags, 0);
        assert_eq!(volume.to_bits(), 1.0f32.to_bits());
        assert_eq!(pan.to_bits(), 0.0f32.to_bits());
        PLAYED_COUNT.set(PLAYED_COUNT.get() + 1);
    }

    register_checked(&crate::drawing::tests::declared());
    PLAYED_COUNT.set(0);
    let audio_sys = Object::new(0x20).u64(0, 1);
    let holder = Object::new(0x10).u64(0, audio_sys.at() as u64);
    let app = Object::new(APP_SERVICES + 8).u64(APP_SERVICES, holder.at() as u64);
    let image = Image::new();
    image
        .u64(application::globals::APP, app.at() as u64)
        .function(LOOK_UP_SOUND.rva(), lookup_sound as *const ())
        .function(ACTIVE_VOICE.rva(), active_voice as *const ())
        .function(PLAY_SOUND, play_sound as *const ());

    VOICE_ACTIVE.set(true);
    play_named_sound_once(image.memory(), b"war_taxes").unwrap();
    assert_eq!(PLAYED_COUNT.get(), 0);
    VOICE_ACTIVE.set(false);
    play_named_sound_once(image.memory(), b"war_taxes").unwrap();
    assert_eq!(PLAYED_COUNT.get(), 1);
}
