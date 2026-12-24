use super::*;
use eu4_harmony_core_native::{
    objects::campaign::functions::YES,
    test_image::{Image, Object},
};
const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
use eu4_harmony_core_render::input::GuiPos;

fn listener(m: &Memory, receiver: &Object) -> Object {
    Object::new(0x50).u64(0, m.at(DELEGATE) as u64).u64(RECEIVER, receiver.at() as u64).u64(CHANGED, m.at(TEXT_CHANGED) as u64)
}

pub(super) fn scrollbar(m: &Memory, callback: Object) -> Object {
    let graphic = || {
        Object::new(8).points_to(
            0,
            Object::new(0x188)
                .u64(SET_NODE_POSITION, m.at(MOVE_NODE) as u64)
                .u64(NODE_POSITION, m.at(NODE_ORIGIN) as u64)
                .u64(0x180, m.at(eu4_harmony_core_native::objects::gui::sprite_nodes::TILED_SIZE) as u64),
        )
    };
    let button = || Object::new(0x298).u64(0, m.at(classes::BUTTON) as u64).points_to(native::BUTTON_NODE, graphic());
    Object::new(0x700)
        .u64(0, m.at(native::SCROLLBAR_CLASS) as u64)
        .u64(BAR_INTERFACE, m.at(BAR_CLASS) as u64)
        .u64(native::SCROLLBAR_CONTAINER, m.at(classes::CONTAINER) as u64)
        .points_to(THUMB, Object::new(0x200).u64(0, m.at(classes::BACKGROUND) as u64).points_to(native::ATTACHED_NODE, graphic()))
        .points_to(TRACK, Object::new(0x188).u64(0, m.at(TRACK_CLASS) as u64).points_to(TRACK_NODE, graphic()))
        .points_to(DECREMENT, button())
        .points_to(INCREMENT, button())
        .list(LISTENERS, vec![(callback, false)])
}

#[test]
fn each_scroll_change_must_only_update_its_own_control() {
    let image = Image::new();
    let m = image.memory();
    let receiver = Object::new(0x100);
    let callback = listener(m, &receiver);
    let first = Object::new(0x18).u64(list::ITEM, callback.at() as u64);
    let bar = Object::new(0xe0).u64(LISTENERS, first.at() as u64);
    let accepted = || own_listener(m, bar.at(), receiver.at(), m.at(TEXT_CHANGED)).unwrap();
    assert!(accepted());
    assert!(!own_listener(m, bar.at(), receiver.at(), m.at(LIST_CHANGED)).unwrap());
    for offset in [ADJUSTMENT, VALUE_CALLBACK] {
        callback.set(offset, &[1]);
        assert!(!accepted());
        callback.set(offset, &[0]);
    }
    first.set(list::NEXT, &first.at().to_le_bytes());
    assert!(!accepted());
}

// With a usable range the text handler consumes even a non-hit. Only
// the hit branch may change the scrollbar.
extern "system" fn scroll_once(owner: usize, event: usize) {
    let m = Memory { base: 0 };
    if m.u8(owner + native::HIT_STATE) == Ok(1) {
        let Ok(bar) = m.ptr(owner + GuiTextBox::SCROLLBAR) else { return };
        let _ = m.write(bar + BAR_VALUE, &1f32.to_le_bytes());
    }
    let _ = m.write(event + native::HANDLED, &1u16.to_le_bytes());
}

#[test]
fn wheel_keeps_the_native_hover_state_and_stops_at_the_first_consumer() {
    let image = Image::new();
    let m = image.memory();
    image
        .u64(classes::TEXT_BOX, m.at(YES) as u64)
        .u64(classes::TEXT_BOX + 8, m.at(0x15528d0usize) as u64)
        .u64(classes::TEXT_BOX + DISPATCH, m.at(ELEMENT_INPUT) as u64)
        .function(TEXT_WHEEL.rva(), scroll_once as *const ());
    let manager = Object::new(0x200);
    let control =
        || Object::new(0x210).u64(0, m.at(classes::TEXT_BOX) as u64).i32(0x60, -1).u64(0xb8, manager.at() as u64).u8(GuiElement::VISIBLE, 1).u8(TEXT_MASK, 1);
    let target = control();
    let front = control();
    let lower = Object::new(0x120).u64(OWNER, target.at() as u64).u64(0, m.at(classes::TEXT_RENDERER) as u64);
    let upper = Object::new(0x120).u64(OWNER, front.at() as u64);
    let bar = scrollbar(m, listener(m, &target));
    target.set(GuiTextBox::SCROLLBAR, &bar.at().to_le_bytes());
    target.set(GuiTextBox::RENDERER, &lower.at().to_le_bytes());
    let nodes = Object::new(0x80).vector(native::HIT_LIST, &[lower.at() as u64, upper.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: nodes.at(), gui_cursor: GuiPos::new(0, 0) };
    let event = Object::new(0x58);
    // The upper control cannot inherit the lower control's listener.
    front.set(GuiTextBox::SCROLLBAR, &bar.at().to_le_bytes());
    let batch = Batch::capture(m, &scene).unwrap().unwrap();
    assert_eq!(batch.wheel(m, event.at()).unwrap(), Wheel::World);
    assert_eq!(m.u16(event.at() + native::HANDLED).unwrap(), 0);
    front.set(TEXT_IGNORES_WHEEL, &[1]);
    target.set(0x60, &0i32.to_le_bytes());
    let ranked = Batch::capture(m, &scene).unwrap().unwrap();
    assert!(!ranked.0[1].hit);
    assert!(!passes_wheel(m, &ranked.0).unwrap());
    assert_eq!(ranked.wheel(m, event.at()).unwrap(), Wheel::Handled);
    assert_eq!(m.u32(bar.at() + BAR_VALUE).unwrap(), 0);
    target.set(0x60, &(-1i32).to_le_bytes());
    for expected in [Wheel::Scrolled, Wheel::Handled] {
        event.set(native::HANDLED, &[0, 0]);
        assert_eq!(batch.wheel(m, event.at()).unwrap(), expected);
        assert_eq!(m.u16(event.at() + native::HANDLED).unwrap(), 1);
        assert_eq!(m.u8(target.at() + native::HIT_STATE).unwrap(), 0);
    }
    target.set(GuiElement::VISIBLE, &[0]);
    event.set(native::HANDLED, &[0, 0]);
    assert_eq!(batch.wheel(m, event.at()).unwrap(), Wheel::Pass);
    assert!(passes_wheel(m, &pointer::candidates(m, &scene).unwrap().unwrap()).unwrap());
}

#[test]
fn a_map_icon_only_passes_a_mixed_wheel_if_its_listeners_and_capture_are_inert() {
    let image = Image::new();
    let m = image.memory();
    let class = native::GAME_ICON_CLASS;
    image
        .u64(class, m.at(0xfaabd0usize) as u64)
        .u64(class + 8, m.at(0x15528d0usize) as u64)
        .u64(class + DISPATCH, m.at(ELEMENT_INPUT) as u64)
        .u64(class + 0x18, m.at(0x15529a0usize) as u64)
        .u64(class + GuiElement::INPUT, m.at(0x1592bd0usize) as u64)
        .u64(class + 0x258, m.at(0x1148250usize) as u64);
    let manager = Object::new(0x200);
    let icon = Object::new(0x244).u64(0, m.at(class) as u64).i32(0x60, -1).u64(0xb8, manager.at() as u64).u8(GuiElement::VISIBLE, 1);
    let node = Object::new(0x120).u64(OWNER, icon.at() as u64);
    let nodes = Object::new(0x80).vector(native::HIT_LIST, &[node.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: nodes.at(), gui_cursor: GuiPos::new(0, 0) };
    let owners = pointer::candidates(m, &scene).unwrap().unwrap();
    assert_eq!(owners.len(), 1);
    assert!(passes_wheel(m, &owners).unwrap());
    for field in [0x8c, 0x140] {
        icon.set(field, &[1]);
        assert!(!passes_wheel(m, &owners).unwrap());
        icon.set(field, &[0]);
    }
}
