use super::*;
use eu4_harmony_core_native::{
    objects::campaign::Tag,
    test_image::{Image, Object},
};
use eu4_harmony_core_render::{drawing::interaction::war_taxes, input::GuiPos};
use std::cell::Cell;

fn image() -> Image {
    let image = Image::new();
    let m = image.memory();
    image
        .u64(classes::BUTTON, m.at(0x10b3b40usize) as u64)
        .u64(classes::BUTTON + 8, m.at(0x15528d0usize) as u64)
        .u64(classes::BUTTON + scroll::DISPATCH, m.at(ELEMENT_INPUT) as u64)
        .u64(classes::BUTTON + 0x18, m.at(0x15529a0usize) as u64)
        .u64(classes::BUTTON + element::INPUT, m.at(BUTTON_INPUT) as u64)
        .u64(classes::BUTTON + prefix::STATE_SLOT, m.at(prefix::STATE_METHOD) as u64);
    image
}

fn control(m: &Memory, manager: &Object) -> Object {
    Object::new(0x298)
        .u64(0, m.at(classes::BUTTON) as u64)
        .u64(0xb8, manager.at() as u64)
        .u8(element::VISIBLE, 1)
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
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x250).u8(ENABLE_SHORTCUTS, 1);
    let f1 = 0x4000_003a;
    let key = Object::new(0x58).u32(0, f1);
    let back = control(m, &manager).u32(button::KEY, f1);
    let front = control(m, &manager).u32(OTHER_KEY, f1).i32(OTHER_KEY + button::MODIFIER, 1);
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
    front.set(OTHER_KEY + button::MODIFIER, &0i32.to_le_bytes());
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
    front.set(element::DEAD, &[1]);
    assert_eq!(selected(), Some(back.at()));
    key.set(SCAN, &0x35u32.to_le_bytes());
    assert!(Shortcut::read(m, manager.at(), key.at()).unwrap().is_none());
}

#[test]
fn release_rechecks_the_original_order_even_if_the_same_address_is_reused() {
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x250);
    let button = control(m, &manager);
    let node = node(&button);
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &[node.at() as u64]).vector(native::HIT_LIST, &[node.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(0, 0) };
    let original = Action::from(war_taxes(Tag(7), false));
    let other = Action::from(war_taxes(Tag(7), true));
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
                assert_eq!(consumed.get(), 2);
                assert!(!held());
                assert!(order == original);
                sent = true;
                Ok(())
            }
        )
        .unwrap());
        assert!(!held());
        assert_eq!(sent, release.as_ref() == Some(&original));
        assert_eq!(consumed.get(), 2);
        assert!(!dispatch_with(m, &scene, Input::Release, |_| unreachable!(), consume, |_| unreachable!()).unwrap());
    }
}
