#[test]
fn only_live_confirmation_buttons_pass_through_until_reset_or_destruction() {
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn find(window: usize, name: *const std::ffi::c_char, out: *mut usize) -> usize {
        let offset = match unsafe { CStr::from_ptr(name) }.to_bytes() {
            b"AgreeButton" => 8,
            b"DeclineButton" => 16,
            _ => return 0,
        };
        unsafe { *out = window + offset };
        1
    }
    let image = Image::new();
    let m = image.memory();
    image.function(BUTTON.rva(), find as *const ());
    let window = Object::new(0x100).points_to(0, Object::new(0x80).u64(0x78, m.at(BUTTON) as u64)).u8(GuiWindow::OPEN, 1);
    let dialog = Object::new(SIZE).u64(GuiDialog::WINDOW, window.at() as u64);
    let storage = dialog.at() + AGREE_STORAGE;
    dialog.set(AGREE_STORAGE + FUNCTION_TARGET, &storage.to_ne_bytes());
    let owns = |offset| owns_live_button(m, window.at() + offset);
    track_agree(storage);
    assert!(owns(8) && owns(16));
    assert!(!owns(24));
    window.set(GuiWindow::OPEN, &[0]);
    assert!(!owns(8));
    window.set(GuiWindow::OPEN, &[1]);
    assert!(!owns(16));
    track_agree(storage);
    window.set(GuiWindow::DEAD, &[1]);
    assert!(!owns(16));
    window.set(GuiWindow::DEAD, &[0]);
    track_agree(storage);
    forget_agree(storage);
    assert!(!owns(8));
    track_agree(storage);
    reset();
    assert!(!owns(16));
}

#[test]
fn government_choices_preserve_the_last_monarchy_and_reject_unavailable_choices() {
    let mut form = Government { kind: 0, local: false, revolution: true, own: true };
    form.choose(4);
    form.choose(2);
    assert!(form.selected(2));
    for index in [3, 4] {
        assert!(!form.enabled(index) && !form.selected(index));
        form.choose(index);
    }
    form.choose(0);
    assert!(form.selected(4));
    form.choose(3);
    assert!(form.selected(3) && !form.selected(4));
    let mut restricted = Government { kind: 0, local: true, revolution: false, own: false };
    restricted.choose(2);
    restricted.choose(3);
    assert!(restricted.selected(0) && restricted.selected(4));
    restricted.choose(1);
    assert!(restricted.selected(1) && !restricted.enabled(4));
}

use super::*;
use crate::publication::{MissionCancelKind, MissionCancelOrder};
const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
const ARMY: MapUnitId = MapUnitId { kind: MapUnitKind::Army, id: 7 };
const FLEET: MapUnitId = MapUnitId { kind: MapUnitKind::Navy, id: 9 };

#[test]
fn domain_dialog_keeps_the_clicked_order_and_only_agreement_submits_it() {
    use eu4_harmony_core_domain::development::Command;
    let _guard = test_publication_lock();
    let bus = panel_bus();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
    let make = |count| {
        let commands = Box::new([DomainCommand::Development(Command::Debase(count))]);
        let prompt = Prompt::Domain { actor: ACTOR, commands, declaration: None, after_accept: None };
        Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt, used: AtomicBool::new(false) }) }
    };
    drop(make(1));
    let agree = make(4);
    let stale = make(2);
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    unsafe {
        (TABLE.invoke)(&agree);
        (TABLE.invoke)(&agree);
    }
    let batch = bus.take_inputs();
    assert_eq!(batch.inputs.len(), 1);
    assert!(matches!(
        batch.inputs[0].payload,
        InputPayload::Command { command: OrderedCommand::Domain { actor: Some(ACTOR), command: DomainCommand::Development(Command::Debase(4)) }, .. }
    ));
    bus.reset_world(true);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    assert_eq!(stale.answer.prompt.accept(root), Err(SubmitRefusal::Expired));
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
}
#[test]
fn map_dialog_copy_confirms_once_and_cancels_before_moving() {
    let _guard = test_publication_lock();
    let bus = panel_bus();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
    let prompt = MissionCancelPrompt {
        text: Default::default(),
        actor: ACTOR,
        destination: ProvinceId::new(4).unwrap(),
        order: MissionCancelOrder::Direct { unit: ARMY, shift: true, force_transport: false },
        kind: MissionCancelKind::CarpetSiege,
        cancel_armies: Box::new([ARMY]),
    };
    let expected: Vec<_> = OrderedCommand::confirmed_mission_move(&prompt).collect();
    let source = Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt: Prompt::Mission(prompt), used: AtomicBool::new(false) }) };
    GuiInputs::fill_for_test(root);
    unsafe { (TABLE.invoke)(&source) };
    assert!(!source.answer.used.load(Ordering::Acquire));
    GuiInputs::retry(&Memory { base: 0 }, 0);
    let slots = bus.saturate_events();
    bus.release_events(1);
    let mut storage = std::mem::MaybeUninit::uninit();
    unsafe {
        let cloned = (TABLE.copy)(&source, storage.as_mut_ptr());
        (TABLE.invoke)(cloned);
        (TABLE.destroy)(cloned, 0);
        (TABLE.invoke)(&source);
    }
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    bus.release_events(slots - 1);
    crate::invalidate_device();
    GuiInputs::retry(&Memory { base: 0 }, 0);
    GuiInputs::retry(&Memory { base: 0 }, 0);
    assert_eq!(bus.metrics().pending_ordered_inputs, 2);
    let batch = bus.take_inputs();
    let actual: Vec<_> = batch
        .inputs
        .iter()
        .map(|item| match &item.payload {
            InputPayload::Command { command, .. } => command.clone(),
            _ => panic!(),
        })
        .collect();
    assert_eq!(actual, expected);
}
#[test]
fn map_transport_cannot_retarget_an_old_viewer() {
    let _guard = test_publication_lock();
    let bus = panel_bus();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
    let prompt = Prompt::Transport(AutoTransportPrompt {
        text: Default::default(),
        actor: ACTOR,
        destination: ProvinceId::new(2).unwrap(),
        shift: false,
        force: true,
        armies: Box::new([ARMY]),
        candidate_fleets: Box::new([FLEET]),
    });
    assert!(prompt.accept(root).is_ok());
    bus.reset_world(true);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    assert_eq!(prompt.accept(root), Err(SubmitRefusal::Expired));
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
}
