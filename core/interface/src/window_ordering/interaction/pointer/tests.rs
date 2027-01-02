use super::*;

const DEAD: usize = eu4_harmony_core_native::objects::gui::GuiElement::DEAD;
const VISIBLE: usize = eu4_harmony_core_native::objects::gui::GuiElement::VISIBLE;
use eu4_harmony_core_native::test_image::{Image, Object};
use eu4_harmony_core_render::input::GuiPos;

fn owner(m: &Memory, manager: &Object, rank: i32) -> Object {
    Object::new(0x298)
        .u64(0, m.at(BUTTON) as u64)
        .u64(MANAGER, manager.at() as u64)
        .u8(VISIBLE, 1)
        .i32(RANK_LIMIT, rank)
        .i32(SIGNAL_STATE, 1)
        .points_to(BUTTON_TIMER, Object::new(0x30).u8(TIMER_STOPPED, 1).points_to(0, Object::new(0x38).u64(0x30, m.at(TIMER_RUNNING) as u64)))
}

fn image() -> Image {
    let image = Image::new();
    let m = image.memory();
    image
        .u64(BUTTON, m.at(BUTTON_GATE) as u64)
        .u64(BUTTON + 8, m.at(QUALIFY) as u64)
        .u64(BUTTON + 0x10, m.at(0x1552800usize) as u64)
        .u64(BUTTON + 0x18, m.at(0x15529a0usize) as u64)
        .u64(BUTTON + 0x48, m.at(crate::native_gui::BUTTON_INPUT) as u64)
        .u64(BUTTON + 0x258, m.at(0x1148250usize) as u64);
    image
}

fn sprite(m: &Memory, owner: &Object) -> Object {
    Object::new(0x200).u64(OWNER, owner.at() as u64).u8(SPRITE_FRAME, 1).points_to(0, Object::new(0xa8).u64(SET_IMAGE, m.at(SET_SPRITE) as u64))
}

#[test]
fn duplicate_owner_takes_foremost_rank_without_losing_events() {
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x520);
    let button = owner(m, &manager, 0);
    let hidden = owner(m, &manager, 0).u8(VISIBLE, 0);
    let dead = owner(m, &manager, 0).u8(DEAD, 1);
    let nodes = [sprite(m, &button), sprite(m, &button), sprite(m, &dead), sprite(m, &hidden)];
    let hits = qualify(m, manager.at(), &nodes.each_ref().map(Object::at)).unwrap().unwrap();
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|hit| hit.owner == button.at()));
    assert!(hits.iter().all(|hit| hit.hit));
    assert_eq!(hovered(&hits), Some(button.at()));
    button.set(DISABLED, &[1]);
    assert!(qualify(m, manager.at(), &[nodes[0].at()]).unwrap().is_none());
}

#[test]
fn only_a_native_hover_on_the_entire_current_stack_can_reuse_the_dispatch() {
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x520);
    let front = owner(m, &manager, 0).u8(WAS_HIT, 1).i32(STATE, 2).i32(SIGNAL_STATE, 3);
    let behind = owner(m, &manager, 0);
    let front_node = sprite(m, &front);
    let behind_node = sprite(m, &behind);
    manager.set(native::CURRENT_HIT, &front.at().to_le_bytes());
    let scene = Object::new(0x90)
        .vector(native::HIT_LIST, &[behind_node.at() as u64, front_node.at() as u64])
        .vector(MOUSE_CANDIDATES, &[0, front.at() as u64, 0, behind.at() as u64]);
    let settled = || matches_dispatch(m, manager.at(), scene.at(), front.at()).unwrap();
    assert!(settled());
    for (object, offset) in [
        (&manager, COUNTRY_REFRESH),
        (&manager, super::super::FOCUS),
        (&manager, super::super::INPUT_LISTENERS),
        (&front, WAS_HIT),
        (&front, SIGNAL_STATE),
        (&front, STATE),
        (&front, HELD),
        (&front, POPUP),
        (&front, 0x140), // Even motion calls a button's input filter.
        (&behind, 0x140),
        (&behind, WAS_HIT),
        (&behind, DEAD),
    ] {
        let old = m.u8(object.at() + offset).unwrap();
        object.set(offset, &[old ^ 1]);
        assert!(!settled(), "{offset:#x}");
        object.set(offset, &[old]);
    }
    // The old array can still refer to a retired control. Do not
    // dereference it even when the top hit and length are unchanged.
    let dispatch = m.ptr(scene.at() + MOUSE_CANDIDATES).unwrap();
    m.write(dispatch + ENTRY + 8, &1usize.to_le_bytes()).unwrap();
    assert!(!settled());
    m.write(dispatch + ENTRY + 8, &behind.at().to_le_bytes()).unwrap();
    assert!(settled());
    image.u64(BUTTON + 0x48, 1);
    assert!(!settled());
    image.u64(BUTTON + 0x48, m.at(crate::native_gui::BUTTON_INPUT) as u64);
    manager.set(native::CURRENT_HIT, &behind.at().to_le_bytes());
    assert!(!settled());
}

#[test]
fn a_labeled_button_can_continue_a_native_hover_only_after_the_effect_has_settled() {
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x520);
    let definition = Object::new(HOVER_EFFECT + 4).u32(KIND, STYLED).i32(HOVER_EFFECT, -1);
    let methods = Object::new(DEFINITION_SLOT + 8).u64(DEFINITION_SLOT, m.at(GET_DEFINITION) as u64);
    let label = Object::new(TEXT_EFFECT + 4).u64(0, m.at(TEXT_RENDERER) as u64).i32(TEXT_EFFECT, -1);
    let button = owner(m, &manager, -1).u8(WAS_HIT, 1).i32(STATE, 2).i32(SIGNAL_STATE, 3).u64(native::BUTTON_EXTRA, label.at() as u64);
    let node = sprite(m, &button).u64(0, methods.at() as u64).u64(DEFINITION, definition.at() as u64);
    button.set(native::BUTTON_NODE, &node.at().to_le_bytes());
    manager.set(native::CURRENT_HIT, &button.at().to_le_bytes());
    let scene = Object::new(0x90).vector(native::HIT_LIST, &[node.at() as u64]).vector(MOUSE_CANDIDATES, &[0, button.at() as u64]);
    let settled = || matches_dispatch(m, manager.at(), scene.at(), button.at()).unwrap();
    assert!(settled());
    assert_eq!(transition(m, button.at(), 3, false).unwrap(), None);
    label.set(TEXT_EFFECT, &0i32.to_le_bytes());
    assert!(!settled());
    assert_eq!(m.i32(label.at() + TEXT_EFFECT).unwrap(), 0);
    definition.set(KIND, &0x10fu32.to_le_bytes());
    assert!(settled());
    for (object, offset) in [(&label, 0), (&methods, DEFINITION_SLOT), (&node, DEFINITION), (&button, native::BUTTON_NODE)] {
        let original = m.ptr(object.at() + offset).unwrap();
        object.set(offset, &0usize.to_le_bytes());
        assert!(!settled());
        object.set(offset, &original.to_le_bytes());
    }
}

#[test]
fn negative_rank_counts_and_a_failed_threshold_still_occludes() {
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x520);
    let under = owner(m, &manager, -1);
    let blocked = owner(m, &manager, 0);
    let above = owner(m, &manager, -2);
    let nodes = [sprite(m, &under), sprite(m, &blocked), sprite(m, &above)];
    let hits = qualify(m, manager.at(), &nodes.each_ref().map(Object::at)).unwrap().unwrap();
    assert!(!hits[0].hit && !hits[1].hit && hits[2].hit);
    assert_eq!(hovered(&hits), None);
    let hits = qualify(m, manager.at(), &[nodes[0].at(), nodes[2].at()]).unwrap().unwrap();
    assert_eq!(hovered(&hits), Some(under.at()));
}

#[test]
fn only_idle_button_pictures_transition() {
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x520);
    let button = owner(m, &manager, 0).u8(SELECTED, 1);
    assert_eq!(transition(m, button.at(), 5, true).unwrap(), Some(7));
    assert_eq!(transition(m, button.at(), 7, false).unwrap(), Some(5));
    for state in [1, 2, 3, 4, 6] {
        assert_eq!(transition(m, button.at(), state, true).unwrap(), None);
    }
    for offset in [STATE, SIGNAL_STATE, HELD, RELEASING, SKIP_HOVER, POPUP, native::BUTTON_EXTRA] {
        let other = owner(m, &manager, 0).u8(offset, if offset == SIGNAL_STATE { 2 } else { 1 });
        assert_eq!(transition(m, other.at(), 1, true).unwrap(), None);
    }
    let timer = m.ptr(button.at() + BUTTON_TIMER).unwrap();
    m.write(timer + TIMER_STOPPED, &[0]).unwrap();
    assert_eq!(transition(m, button.at(), 5, true).unwrap(), None);
}

extern "C" fn set_sprite(node: usize, frame: usize) -> usize {
    (Memory { base: 0 }).write(node + SPRITE_FRAME, &(frame as u16).to_le_bytes()).unwrap();
    0
}

#[test]
fn a_press_survives_motion_and_can_finish_hovered_or_cancelled() {
    let image = image();
    image.function(SET_SPRITE.rva(), set_sprite as *const ());
    let m = image.memory();
    let manager = Object::new(0x520);
    let button = owner(m, &manager, 0).u8(SELECTED, 1);
    let node = sprite(m, &button);
    button.set(native::BUTTON_NODE, &node.at().to_le_bytes());
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &[node.at() as u64]).vector(native::HIT_LIST, &[]);
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(0, 0) };
    for (over, frame, state) in [(true, 7, 2), (false, 5, 0)] {
        assert!(press(m, button.at(), true, true).unwrap());
        assert!(!advance(m, &scene).unwrap());
        assert_eq!(m.u16(node.at() + SPRITE_FRAME).unwrap(), 6);
        assert_eq!(m.i32(button.at() + STATE).unwrap(), 1);
        assert!(press(m, button.at(), false, over).unwrap());
        assert_eq!(m.u16(node.at() + SPRITE_FRAME).unwrap(), frame);
        assert_eq!(m.i32(button.at() + STATE).unwrap(), state);
        assert_eq!(m.i32(button.at() + SIGNAL_STATE).unwrap(), 1);
        assert!(!press(m, button.at(), false, over).unwrap());
    }
}

#[test]
fn hover_and_leave_change_only_the_live_visual_and_are_idempotent() {
    let image = image();
    image.function(SET_SPRITE.rva(), set_sprite as *const ());
    let m = image.memory();
    let manager = Object::new(0x520);
    let button = owner(m, &manager, 0);
    let node = sprite(m, &button);
    button.set(native::BUTTON_NODE, &node.at().to_le_bytes());
    let layout = Object::new(0x90).vector(native::OWNER_LIST, &[node.at() as u64]).vector(native::HIT_LIST, &[node.at() as u64]);
    let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: GuiPos::new(100, 10) };
    let before = m.bytes(button.at(), 0x298).unwrap();
    assert!(advance(m, &scene).unwrap());
    assert_eq!(m.u16(node.at() + SPRITE_FRAME).unwrap(), 3);
    assert!(!advance(m, &scene).unwrap());
    let unknown = owner(m, &manager, 0).points_to(0, Object::new(0x10));
    let other = sprite(m, &unknown);
    let layout = layout.vector(native::HIT_LIST, &[other.at() as u64]);
    let scene = Scene { scene: layout.at(), ..scene };
    assert!(advance(m, &scene).unwrap());
    assert_eq!(m.u16(node.at() + SPRITE_FRAME).unwrap(), 1);
    assert!(!advance(m, &scene).unwrap());
    // Conversely, returning from an unhovered preview restores a native hover.
    button.set(SIGNAL_STATE, &3i32.to_le_bytes());
    assert!(advance(m, &scene).unwrap());
    assert_eq!(m.u16(node.at() + SPRITE_FRAME).unwrap(), 3);
    button.set(SIGNAL_STATE, &1i32.to_le_bytes());
    let layout = layout.vector(native::HIT_LIST, &[]);
    let scene = Scene { scene: layout.at(), ..scene };
    assert!(advance(m, &scene).unwrap());
    assert_eq!(m.u16(node.at() + SPRITE_FRAME).unwrap(), 1);
    assert!(!advance(m, &scene).unwrap());
    assert_eq!(before, m.bytes(button.at(), 0x298).unwrap());
}

#[test]
fn disabled_button_is_excluded_from_mouse_candidates_but_accepted_by_established_tooltip_hit() {
    use eu4_harmony_core_native::objects::gui::globals::MANAGER as GLOBAL_MANAGER;
    const MANAGER_SCENE: usize = eu4_harmony_core_native::objects::gui::GuiManager::SCENE;
    let image = image();
    let m = image.memory();
    let manager = Object::new(0x520);
    let disabled_btn = owner(m, &manager, 0).u8(DISABLED, 1);
    let btn_node = sprite(m, &disabled_btn);
    disabled_btn.set(native::BUTTON_NODE, &btn_node.at().to_le_bytes());
    let scene = Object::new(0x90).vector(native::HIT_LIST, &[btn_node.at() as u64]);
    manager.set(MANAGER_SCENE, &scene.at().to_le_bytes());
    image.u64(GLOBAL_MANAGER, manager.at() as u64);

    // Disabled button fails mouse-click candidate qualification...
    assert!(qualify(m, manager.at(), &[btn_node.at()]).unwrap().is_none());
    // ...while native tooltip hit-testing (`0x14debe0`) still selects it as top visible owner!
    assert_eq!(native::hit_list_top_owner(m).unwrap(), Some(disabled_btn.at()));
    assert!(matches_non_mouse_tooltip_hit(m, manager.at(), scene.at(), disabled_btn.at(), true).unwrap());
}
