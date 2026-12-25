use super::*;
use eu4_harmony_core_native::{
    objects::campaign::Tag,
    test_image::{Image, Object},
};
use eu4_harmony_core_render::{
    drawing::panels::{
        scripted, scripted_window_destroyed, world_executor, GuiPassGuard, HostWindowId, ScriptedButtonAppearance, ScriptedButtonEval, ScriptedHostScope,
        SpriteFrame,
    },
    input::GuiPos,
};
use std::cell::Cell;

mod scripted_clicks;

fn image() -> Image {
    let image = Image::new();
    let m = image.memory();
    image
        .u64(globals::MANAGER, 0)
        .u64(classes::BUTTON, m.at(0x10b3b40usize) as u64)
        .u64(classes::BUTTON + 8, m.at(0x15528d0usize) as u64)
        .u64(classes::BUTTON + scroll::DISPATCH, m.at(ELEMENT_INPUT) as u64)
        .u64(classes::BUTTON + 0x18, m.at(0x15529a0usize) as u64)
        .u64(classes::BUTTON + GuiElement::INPUT, m.at(BUTTON_INPUT) as u64)
        .u64(classes::BUTTON + prefix::STATE_SLOT, m.at(prefix::STATE_METHOD) as u64)
        .u64(SECONDARY_INPUT, 0);
    image
}

fn control(m: &Memory, manager: &Object) -> Object {
    Object::new(0x298)
        .u64(0, m.at(classes::BUTTON) as u64)
        .u64(0xb8, manager.at() as u64)
        .u8(GuiElement::VISIBLE, 1)
        .u8(KEYBOARD, 1)
        .u8(MASK, 1)
        .u8(LEFT, 1)
        .points_to(0x158, Object::new(0x30).u8(0x28, 1).points_to(0, Object::new(0x38).u64(0x30, m.at(0x15e4c70usize) as u64)))
}

fn node(button: &Object) -> Object {
    let node = Object::new(0x120).u64(OWNER, button.at() as u64).points_to(0, Object::new(0xa8));
    button.set(native::BUTTON_NODE, &node.at().to_le_bytes());
    node
}

#[test]
fn shortcuts_use_both_bindings_and_stop_at_a_foreground_owner_without_a_binding() {
    let _lock = panels::test_publication_lock();
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x250).u8(ENABLE_SHORTCUTS, 1);
    let f1 = 0x4000_003a;
    let key = Object::new(0x58).u32(0, f1);
    let back = control(m, &manager).u32(GuiButton::KEY, f1);
    let front = control(m, &manager).u32(OTHER_KEY, f1).i32(OTHER_KEY + GuiButton::MODIFIER, 1);
    let nodes = [node(&back), node(&front)];
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &nodes.each_ref().map(|n| n.at() as u64));
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(0, 0) };
    let selected = || target(m, &scene, Shortcut::read(m, manager.at(), key.at()).unwrap()).unwrap();
    assert_eq!(selected(), Some(back.at()));
    key.set(MODIFIER, &1i32.to_le_bytes());
    assert_eq!(selected(), Some(front.at()));
    assert!(!dispatch_with(
        m,
        &scene,
        Input::Key(key.at()),
        |button| {
            assert_eq!(button, front.at());
            Ok(None)
        },
        || unreachable!(),
        |_| unreachable!()
    )
    .unwrap());
    key.set(MODIFIER, &0i32.to_le_bytes());
    front.set(OTHER_KEY + GuiButton::MODIFIER, &0i32.to_le_bytes());
    front.set(prefix::INPUT_FILTER, &1usize.to_le_bytes());
    assert_eq!(selected(), None);
    let candidates = || shortcut_targets(m, &scene, key.at()).unwrap().into_iter().map(|t| t.owner).collect::<Vec<_>>();
    assert_eq!(candidates(), [front.at(), back.at()]);
    let focus = control(m, &manager);
    manager.set(super::super::FOCUS, &focus.at().to_le_bytes());
    assert_eq!(candidates(), [focus.at(), front.at(), back.at()]);
    front.set(prefix::INPUT_FILTER, &0usize.to_le_bytes());
    assert_eq!(candidates(), [focus.at(), front.at(), back.at()]);
    front.set(prefix::INPUT_FILTER, &1usize.to_le_bytes());
    front.set(0x8c, &[1]);
    assert_eq!(selected(), None);
    front.set(GuiElement::DEAD, &[1]);
    assert_eq!(selected(), Some(back.at()));
    key.set(SCAN, &0x35u32.to_le_bytes());
    assert!(Shortcut::read(m, manager.at(), key.at()).unwrap().is_none());
}

fn publish_button(host: usize, owner: usize, actor: Tag, raised: bool) -> panels::PublishedReceiver {
    let command = eu4_harmony_core_world::domain::development::Command::WarTaxes { expected_raised: raised, target_raised: !raised };
    panels::PublishedReceiver::publish(
        HostWindowId::from_addr(host),
        DisplayedObjectId::from_addr(owner),
        Some(actor),
        panels::DomainCommand::Development(command),
    )
    .unwrap()
}

#[test]
fn release_rechecks_the_original_order_even_if_the_same_address_is_reused() {
    let _lock = panels::test_publication_lock();
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x250);
    let button = control(m, &manager);
    let node = node(&button);
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &[node.at() as u64]).vector(native::HIT_LIST, &[node.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(0, 0) };
    let actor = scripted_clicks::FRA;
    world_executor().install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(actor)).unwrap();
    let _previous = publish_button(manager.at(), button.at(), actor, true);
    let other = Action::resolve(0, button.at()).unwrap();
    let _current = publish_button(manager.at(), button.at(), actor, false);
    let original = Action::resolve(0, button.at()).unwrap();
    // A retired target is only an identity. A release elsewhere must never
    // use that address to read eligibility or mutate a pressed latch.
    let mut retired = Press::capture(m, button.at(), original.clone()).unwrap();
    retired.key = 1;
    PRESS.replace(Some(retired));
    assert!(dispatch_with(m, &scene, Input::Release, |_| Ok(None), || Ok(()), |_| unreachable!()).unwrap());
    assert!(!held());

    for release in [None, Some(other), Some(original.clone())] {
        let consumed = Cell::new(0);
        let consume = || {
            consumed.set(consumed.get() + 1);
            Ok(())
        };
        assert!(dispatch_with(m, &scene, Input::Press, |_| Ok(Some(original.clone())), consume, |_| unreachable!()).unwrap());
        assert!(held());
        assert!(!dispatch_with(m, &scene, Input::Key(0), |_| unreachable!(), consume, |_| unreachable!()).unwrap());
        let mut sent = false;
        assert!(dispatch_with(
            m,
            &scene,
            Input::Release,
            |_| Ok(release.clone()),
            consume,
            |order| {
                assert_eq!(consumed.get(), 1);
                assert!(held());
                assert!(order.action == original);
                sent = true;
                Ok(ApplyOutcome::Handled)
            }
        )
        .unwrap());
        assert!(!held());
        assert_eq!(sent, release.as_ref() == Some(&original));
        assert_eq!(consumed.get(), 2);
        assert!(!dispatch_with(m, &scene, Input::Release, |_| unreachable!(), consume, |_| unreachable!()).unwrap());
    }
}

#[test]
fn in_place_rebind_visibility_loss_or_disablement_between_press_and_release_cancels_at_same_address() {
    let _lock = panels::test_publication_lock();
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x250);
    let btn = control(m, &manager).i32(GuiButton::FRAME, 1).i32(GuiButton::INDEX, 3);
    let btn_node = node(&btn);
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &[btn_node.at() as u64]).vector(native::HIT_LIST, &[btn_node.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(0, 0) };
    let actor = scripted_clicks::FRA;
    world_executor().install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(actor)).unwrap();
    let _receiver = publish_button(manager.at(), btn.at(), actor, false);
    let action = Action::resolve(0, btn.at()).unwrap();

    // Mutate each binding-sensitive field or visibility/eligibility flag at the
    // EXACT SAME button address between Press and Release: every single one
    // must cancel the click and clear the held state!
    for mutation in ["frame", "index", "provider", "key", "prohibit_show", "disabled", "hidden"] {
        assert!(dispatch_with(m, &scene, Input::Press, |_| Ok(Some(action.clone())), || Ok(()), |_| unreachable!()).unwrap());
        assert!(held());
        assert_eq!(m.i32(btn.at() + pointer::STATE).unwrap(), 1);

        match mutation {
            "frame" => btn.set(GuiButton::FRAME, &2i32.to_le_bytes()),
            "index" => btn.set(GuiButton::INDEX, &4i32.to_le_bytes()),
            "provider" => btn.set(GuiButton::PROVIDER, &99usize.to_le_bytes()),
            "key" => btn.set(GuiButton::KEY, &0x41i32.to_le_bytes()),
            "prohibit_show" => btn.set(BUTTON_PROHIBIT_SHOW, &[1]),
            "disabled" => btn.set(pointer::DISABLED, &[1]),
            "hidden" => btn.set(GuiElement::VISIBLE, &[0]),
            _ => unreachable!(),
        }

        let mut fired = false;
        assert!(dispatch_with(
            m,
            &scene,
            Input::Release,
            |_| Ok(Some(action.clone())),
            || Ok(()),
            |_| {
                fired = true;
                Ok(ApplyOutcome::Handled)
            }
        )
        .unwrap());
        assert!(!fired, "mutation `{mutation}` at same address must cancel release");
        assert!(!held());
        assert_eq!(m.i32(btn.at() + pointer::STATE).unwrap(), 0, "button pressed latch must reset on `{mutation}`");

        // Restore fields for next iteration.
        btn.set(GuiButton::FRAME, &1i32.to_le_bytes());
        btn.set(GuiButton::INDEX, &3i32.to_le_bytes());
        btn.set(GuiButton::PROVIDER, &0usize.to_le_bytes());
        btn.set(GuiButton::KEY, &0i32.to_le_bytes());
        btn.set(BUTTON_PROHIBIT_SHOW, &[0]);
        btn.set(pointer::DISABLED, &[0]);
        btn.set(GuiElement::VISIBLE, &[1]);
    }
}

#[test]
fn scripted_button_press_locks_in_scope_cancels_on_same_address_lifetime_rebind_and_never_redirects_via_current_selection() {
    if !scripted_clicks::in_child() {
        return;
    }
    let _lock = panels::test_publication_lock();
    let image = scripted_clicks::hooked_image();
    let m = image.memory();
    let manager = Object::new(0x250);
    let btn = control(m, &manager).string(0x38, "preview_branch");
    let btn_node = node(&btn);
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &[btn_node.at() as u64]).vector(native::HIT_LIST, &[btn_node.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(0, 0) };

    let host_win = scripted_clicks::window(&btn, "preview_branch");
    let host_id = HostWindowId::from_addr(host_win.at());
    let scope = |country| ScriptedHostScope::target_country(scripted_clicks::FRA, country);
    let project = |country, enabled| {
        scripted_clicks::project(
            m,
            &host_win,
            scope(country),
            "preview_branch",
            ScriptedButtonEval::Visible { enabled, appearance: ScriptedButtonAppearance::Frame(SpriteFrame::new(1)) },
        );
        GuiPassGuard::enter(m, None)
    };
    let guard = project(scripted_clicks::ENG, true);
    assert!(dispatch(m, 0xdead, &scene, Input::Press, || Ok(())).unwrap());
    assert!(held());

    drop(guard);
    let guard = project(scripted_clicks::HAB, true);
    btn.set(GuiButton::DOUBLE_CLICK, &[1]);
    let double = Object::new(0x80).u32(MouseInput::DEVICE, MouseInput::MOUSE).u32(MouseInput::KIND, MouseInput::DOUBLE).u32(MouseInput::BUTTON, 1);
    assert!(!native_allowed(m, btn.at(), double.at()).unwrap(), "a double click must recheck the held press");
    assert!(dispatch(m, 0xdead, &scene, Input::Release, || Ok(())).unwrap());
    assert!(!held());
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);
    assert!(dispatch(m, 0xdead, &scene, Input::Press, || Ok(())).unwrap());
    let unrelated_win = Object::new(0x200).u64(scripted::MISSIONS_TARGET_COUNTRY, scripted_clicks::ENG.0);
    assert_ne!(unrelated_win.at(), host_win.at());
    assert!(dispatch(m, 0xdead, &scene, Input::Release, || Ok(())).unwrap());
    drop(guard);
    scripted_clicks::assert_one_click(scope(scripted_clicks::HAB), "preview_branch");
    scripted_window_destroyed(host_id);
    let _guard = project(scripted_clicks::HAB, false);
    for (device, kind, mouse_button, allowed) in [
        (0, 1, 0, true),
        (0, 2, 0, true),
        (0, 3, 1, true),
        (0, 4, 2, true),
        (0, 4, 1, false),
        (0, MouseInput::DOUBLE, 1, false),
        (0, MouseInput::DOUBLE, 2, true),
        (1, 0, 0, true),
    ] {
        let event = Object::new(0x80).u32(MouseInput::DEVICE, device).u32(MouseInput::KIND, kind).u32(MouseInput::BUTTON, mouse_button);
        assert_eq!(native_allowed(m, btn.at(), event.at()).unwrap(), allowed);
        assert_eq!(m.u16(event.at() + native::HANDLED).unwrap() == 0, allowed);
    }
    btn.set(GuiButton::DOUBLE_CLICK, &[0]);
    assert!(native_allowed(m, btn.at(), double.at()).unwrap());
    scripted_window_destroyed(host_id);
}

#[test]
fn only_a_matching_shortcut_is_rejected_for_an_ineligible_scripted_button() {
    if !scripted_clicks::in_child() {
        return;
    }
    let _lock = panels::test_publication_lock();
    let image = scripted_clicks::hooked_image();
    let m = image.memory();
    let manager = Object::new(0x250).u8(ENABLE_SHORTCUTS, 1);
    image.u64(globals::MANAGER, manager.at() as u64);
    let btn = control(m, &manager).string(0x38, "preview_branch").u32(OTHER_KEY, 42).i32(OTHER_KEY + GuiButton::MODIFIER, 2);
    let host = scripted_clicks::window(&btn, "preview_branch");
    scripted_clicks::project(
        m,
        &host,
        ScriptedHostScope::player(scripted_clicks::FRA),
        "preview_branch",
        ScriptedButtonEval::Visible { enabled: false, appearance: ScriptedButtonAppearance::Frame(SpriteFrame::new(1)) },
    );
    let _pass = GuiPassGuard::enter(m, None);
    for (code, modifier) in [(0x1b, 0), (42, -1), (42, 0), (42, 2)] {
        let key = Object::new(0x58).u32(MouseInput::DEVICE, 1).u32(0, code).i32(MODIFIER, modifier);
        let result = native_handler(m, btn.at(), key.at()).unwrap();
        let rejected = modifier == 2;
        assert!(matches!((result, rejected), (Dispatch::Pass, false) | (Dispatch::Reject, true)));
        assert_eq!(m.u16(key.at() + native::HANDLED), Ok(if rejected { u16::MAX } else { 0 }));
    }
    scripted_window_destroyed(HostWindowId::from_addr(host.at()));
}

#[test]
fn native_decision_shortcuts_use_the_same_credential_and_a_rebuilt_row_cancels_release() {
    let _guard = panels::test_publication_lock();
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x250).u8(ENABLE_SHORTCUTS, 1);
    image.u64(globals::MANAGER, manager.at() as u64);
    let btn = control(m, &manager).u32(GuiButton::KEY, 42);
    let owner = btn.at();
    let btn_node = node(&btn);
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &[btn_node.at() as u64]).vector(native::HIT_LIST, &[btn_node.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(0, 0) };
    let key = Object::new(0x58).u32(0, 42).u32(MouseInput::DEVICE, 1);
    assert!(matches!(native_handler(m, owner, key.at()).unwrap(), Dispatch::Pass));
    let bus = world_executor();
    bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    let first = panels::test_decision_binding(HostWindowId::from_addr(15), DisplayedObjectId::from_addr(owner));
    let Dispatch::Receiver(press) = native_handler(m, owner, key.at()).unwrap() else { panic!() };
    assert!(press.still_bound(m).unwrap());
    let resolve = |owner| Ok(Action::resolve(0, owner));
    assert!(dispatch_with(m, &scene, Input::Press, resolve, || Ok(()), |_| unreachable!()).unwrap());
    let _next = panels::test_decision_binding(HostWindowId::from_addr(15), DisplayedObjectId::from_addr(owner));
    drop(first);
    assert!(!press.still_bound(m).unwrap());
    assert!(dispatch_with(m, &scene, Input::Release, resolve, || Ok(()), |_| unreachable!()).unwrap());
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    let ctx = bus.active_context().unwrap();
    assert!(!dispatch_with(
        m,
        &scene,
        Input::Key(key.at()),
        resolve,
        || unreachable!("a full queue must retain the key"),
        |p| {
            // Fill the queue after resolving the shortcut, just before submission.
            for _ in 0..panels::MAX_ORDERED_INPUTS {
                bus.submit(panels::OrderedInput::new(
                    panels::next_input_serial(),
                    ctx.session,
                    ctx.incarnation,
                    ctx.viewer_serial,
                    panels::InputPayload::Pause(panels::PauseInput::SetPlayerPaused(true)),
                ))
                .unwrap();
            }
            p.action.apply(m, 0, p.credential.press_stamp)
        }
    )
    .unwrap());
    while bus.metrics().pending_ordered_inputs != 0 {
        bus.test_take_inputs();
        bus.take_events().acknowledge();
    }
    assert!(dispatch_with(
        m,
        &scene,
        Input::Key(key.at()),
        resolve,
        || {
            assert_eq!(bus.metrics().pending_ordered_inputs, 1);
            Ok(())
        },
        |p| p.action.apply(m, 0, p.credential.press_stamp)
    )
    .unwrap());
    assert_eq!(bus.metrics().pending_ordered_inputs, 1);
}

#[test]
fn full_release_restores_the_picture_and_retries_only_the_original_decision() {
    let _guard = panels::test_publication_lock();
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x250);
    let btn = control(m, &manager);
    let btn_node = node(&btn);
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &[btn_node.at() as u64]).vector(native::HIT_LIST, &[btn_node.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(0, 0) };
    let bus = world_executor();
    image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, manager.at() as u64);
    manager.set(GuiManager::SCENE, &layout.at().to_ne_bytes());
    for rebound in [true, false] {
        let ctx = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        let bind = || panels::test_decision_binding(HostWindowId::from_addr(15), DisplayedObjectId::from_addr(btn.at()));
        let _binding = bind();
        for _ in 0..panels::MAX_ORDERED_INPUTS {
            bus.submit(panels::OrderedInput::new(
                panels::next_input_serial(),
                ctx.session,
                ctx.incarnation,
                ctx.viewer_serial,
                panels::InputPayload::Pause(panels::PauseInput::SetPlayerPaused(true)),
            ))
            .unwrap();
        }
        let resolve = |owner| Ok(Action::resolve(0, owner));
        assert!(dispatch_with(m, &scene, Input::Press, resolve, || Ok(()), |_| unreachable!()).unwrap());
        assert!(!dispatch_with(m, &scene, Input::Release, resolve, || unreachable!("retain the release"), |_| Ok(ApplyOutcome::Full)).unwrap());
        assert!(held());
        assert_eq!(m.i32(btn.at() + GuiButton::STATE).unwrap(), 1);
        let consumed = Cell::new(false);
        assert!(dispatch_with(
            m,
            &scene,
            Input::Release,
            resolve,
            || {
                consumed.set(true);
                Ok(())
            },
            |p| apply(m, 0, &scene, p)
        )
        .unwrap());
        assert!(consumed.get() && !held());
        assert_ne!(m.i32(btn.at() + GuiButton::STATE).unwrap(), 1);
        GuiInputs::retry(m, 0);
        let serial = GuiInputs::pending_serial().unwrap();
        let _replacement = rebound.then(bind);
        while bus.metrics().pending_ordered_inputs != 0 {
            bus.test_take_inputs();
            bus.take_events().acknowledge();
        }
        GuiInputs::retry(m, 0);
        assert!(GuiInputs::pending_serial().is_none());
        assert_eq!(bus.metrics().pending_ordered_inputs, usize::from(!rebound));
        if !rebound {
            assert_eq!(bus.test_take_inputs()[0].serial, serial);
        }
    }
}
