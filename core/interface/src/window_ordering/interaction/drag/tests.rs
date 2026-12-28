use super::*;
use eu4_harmony_core_native::{
    objects::{
        gui::drag::{ADJUSTMENT, CONTEXT, DISPATCH, LISTENER_METHOD, TARGET},
        GuiButton, GuiSignal, GuiTextRenderer,
    },
    test_image::{Image, Object},
};

use eu4_harmony_core_render::input::{GameCursor, GuiPos};

fn listener(m: &Memory, root: usize, method: usize) -> Object {
    Object::new(ADJUSTMENT + 8)
        .points_to(0, Object::new(LISTENER_METHOD + 8).u64(LISTENER_METHOD, m.at(DISPATCH) as u64))
        .u64(CONTEXT, root as u64)
        .u64(TARGET, method as u64)
}

#[test]
fn a_second_action_or_adjusted_context_leaves_the_entire_signal_to_native_input() {
    let m = Memory { base: 0 };
    let root = 0x500;
    for (extra, accepted) in [(0, true), (m.at(MOVE), false), (123, false)] {
        let bg = Object::new(0x200)
            .list(GuiButton::SIGNAL + GuiSignal::LISTENERS, vec![(listener(&m, root, m.at(MOVE)), false), (listener(&m, root, extra), false)]);
        assert_eq!(only_move(&m, bg.at(), MOVE).unwrap().is_some(), accepted);
    }
    let callback = listener(&m, root, m.at(MOVE)).i32(ADJUSTMENT, 1);
    let bg = Object::new(0x200).u64(GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS, callback.at() as u64);
    assert!(only_move(&m, bg.at(), MOVE).unwrap().is_none());
}

#[test]
fn a_held_drag_uses_the_live_cursor_once_and_drops_capture_on_release() {
    // The stand-in only records the delta seen by the native clamp.
    unsafe extern "C" fn record(root: usize, _: usize, now: *const [i32; 2], previous: *const [i32; 2]) -> usize {
        let [x, y] = unsafe { *now };
        let [old_x, old_y] = unsafe { *previous };
        unsafe { ((root + GuiWindow::POSITION) as *mut [i32; 2]).write([x - old_x, y - old_y]) };
        0
    }
    let image = Image::new();
    let m = image.memory();
    let mouse = Object::new(0x120).points_to(0, Object::new(0x100).u64(LEFT_BUTTON, m.at(LEFT_DOWN) as u64)).u8(LEFT_STATE, 1);
    let input = Object::new(0x10).u64(MouseInput::MOUSE_OBJECT, mouse.at() as u64);
    image.u64(globals::INPUT, 0);
    assert_eq!(left_down(m).unwrap(), None);
    image.u64(globals::INPUT, input.at() as u64).function(MOVE.rva(), record as *const ());
    assert_eq!(left_down(m).unwrap(), Some(true));
    let root = Object::new(0xa38)
        .points_to(
            0,
            Object::new(GuiWindow::GET_SIZE + 8)
                .u64(GuiWindow::GET_SIZE, m.at(GET_SIZE) as u64)
                .u64(GuiWindow::SET_POSITION, m.at(functions::SET_POSITION) as u64),
        )
        .u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64)
        .u8(GuiWindow::OPEN, 1)
        .u8(MOVEABLE, 1)
        .u64(WINDOW_SCENE, 0x400);
    let container = Object::new(0x120).u64(0, m.at(classes::CONTAINER) as u64).u64(GuiTextRenderer::OWNER, (root.at() + GuiWindow::GUI) as u64);
    root.set(0xa30, &container.at().to_le_bytes());
    let bg = Object::new(0x200)
        .u64(0, m.at(classes::BACKGROUND) as u64)
        .u8(GuiElement::VISIBLE, 1)
        .u8(WINDOW_BACKGROUND, 1)
        .u8(HAS_PREVIOUS, 1)
        .u32(STATE, 1)
        .u64(HOST, root.at() as u64)
        .points_to(GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS, listener(m, root.at(), m.at(MOVE)))
        .points_to(
            native::ATTACHED_NODE,
            Object::new(8).points_to(0, Object::new(0x188).u64(0x180, m.at(eu4_harmony_core_native::objects::gui::sprite_nodes::TILED_SIZE) as u64)),
        );
    root.set(GuiWindow::BACKGROUND, &bg.at().to_le_bytes());
    let mut registered = [0; 131];
    registered[130] = bg.at() as u64;
    let manager = Object::new(0x160).vector(ELEMENTS, &registered);
    let cursor = GameCursor::from_raw([111, -17]);
    let mut scene = Scene { manager: manager.at(), scene: 0x400, gui_cursor: cursor.to_gui([0.5, 0.5]) };
    let hint = find(m, scene.manager, bg.at()).unwrap();
    assert_eq!(hint, Some(130));
    PRESSED.set(hint);
    assert_eq!(advance(m, &scene).unwrap(), Drag::None);
    assert_eq!(PRESSED.get(), hint);
    bg.set(STATE, &4u32.to_le_bytes());
    assert_eq!(advance(m, &scene).unwrap(), Drag::Window);
    assert_eq!(m.i32(root.at() + GuiWindow::POSITION).unwrap(), 55);
    assert_eq!(m.i32(root.at() + GuiWindow::POSITION + 4).unwrap(), -8);
    assert_eq!(advance(m, &scene).unwrap(), Drag::None);
    assert!(captured());
    scene.gui_cursor = GuiPos::new(56, -7);
    assert_eq!(advance(m, &scene).unwrap(), Drag::Window);
    assert_eq!(m.i32(root.at() + GuiWindow::POSITION).unwrap(), 1);
    assert_eq!(m.i32(root.at() + GuiWindow::POSITION + 4).unwrap(), 1);
    // The stand-in now leaves the same position, just as a screen clamp
    // would. The source cursor still advances without reporting movement.
    scene.gui_cursor = GuiPos::new(57, -6);
    assert_eq!(advance(m, &scene).unwrap(), Drag::Clamped);
    assert!(captured());
    assert_eq!(m.i32(bg.at() + PREVIOUS).unwrap(), 57);
    mouse.set(LEFT_STATE, &[0]);
    assert_eq!(left_down(m).unwrap(), Some(false));
    scene.gui_cursor = GuiPos::new(60, 10);
    assert_eq!(advance(m, &scene).unwrap(), Drag::None);
    assert!(!captured());
    assert_eq!(m.i32(bg.at() + PREVIOUS).unwrap(), 57);
    // A sweep may compact the vector while a drag was held.
    mouse.set(LEFT_STATE, &[1]);
    PRESSED.set(hint);
    let replacement = Object::new(0x160).vector(ELEMENTS, &[0]);
    scene.manager = replacement.at();
    assert_eq!(advance(m, &scene).unwrap(), Drag::None);
    assert_eq!(PRESSED.get(), None);
}

#[test]
fn ordered_mode_never_latches_background_drag_and_sync_clears_stale_capture() {
    use eu4_harmony_core_native::objects::campaign::Tag;
    use eu4_harmony_core_render::drawing::panels;

    let _guard = panels::test_publication_lock();
    let bus = panels::world_executor();
    bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    assert!(panels::uses_ordered_inputs());

    // Even if a prior non-ordered frame left a stale drag index or local press,
    // `sync_ordered` clears both latches so subsequent 3D map left/right clicks
    // are never permanently dropped by `drag::captured()` or `buttons::held()`.
    PRESSED.set(Some(42));
    assert!(captured());
    sync_ordered();
    super::super::buttons::sync_ordered();
    assert!(!captured());
    assert!(!super::super::buttons::held());
}
