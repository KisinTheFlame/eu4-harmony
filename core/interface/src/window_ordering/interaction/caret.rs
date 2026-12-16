//! Advance only the edit box's native blink. The other half of the edit
//! tick measures text and positions the IME, and belongs to normal input.
use super::{dimensions, Scene, FOCUS};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::gui::{classes, edit_box, element, manager, text_renderer},
    points::{GameFunction, Point},
};

const DISABLED: usize = 0x261;
const SHOWN: usize = 0x270;
const TIMER: usize = 0x278;
const CLOCK: usize = 0x1d9de50;
const BLINK: GameFunction<1> = GameFunction::at(0x1534b10);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::EDIT_BOX, 0x40, 0x1534ad0, "edit box input tick"),
        Point::keep(0x1535256, "80 b9 61 02 00 00 00", "disabled edit box").uses(&[DISABLED]),
        Point::keep(BLINK, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8b 89 78 02 00 00", "blink the edit box caret").uses(&[TIMER]),
        Point::keep(0x1534b6d, "3a 9f 70 02 00 00 74 25 48 8b 8f f0 01 00 00 88 9f 70 02 00 00", "caret visibility transition")
            .uses(&[SHOWN, edit_box::CARET_SPRITE]),
        Point::keep(0x15e4c90, "48 8d 05 b9 91 7b 00", "performance counter timer").uses(&[CLOCK]),
        Point::method(CLOCK, 8, 0x15e4ea0, "start the caret timer"),
        Point::method(CLOCK, 0x10, 0x15e4ed0, "stop the caret timer"),
        Point::method(CLOCK, 0x28, 0x15e4f00, "elapsed caret time"),
        Point::method(classes::IMAGE, 0x60, 0x15bd460, "show caret image"),
        Point::method(classes::IMAGE, 0x68, 0x15bd500, "hide caret image"),
        Point::method(classes::IMAGE, 0x70, 0x1148230, "caret image visibility"),
        Point::method(classes::IMAGE, 0x168, 0x15ba180, "position caret image when shown"),
        Point::method(classes::IMAGE, dimensions::NODE_SIZE, 0x15bd8b0, "caret image dimensions"),
    ]
}

fn focused(m: &Memory, manager: usize) -> Result<Option<usize>> {
    let edit = m.ptr(manager + FOCUS)?;
    // The keyboard listener can outlive focus. Check both links and the
    // owning element afresh before following any of its graphical state.
    if edit == 0
        || m.ptr(manager + manager::FOCUSED_LISTENER)? != edit + edit_box::LISTENER
        || m.ptr(edit)? != m.at(classes::EDIT_BOX)
        || m.ptr(edit + edit_box::LISTENER)? != m.at(classes::EDIT_BOX_LISTENER)
        || m.u8(edit + element::DEAD)? != 0
        || m.u8(edit + element::VISIBLE)? == 0
        || m.u8(edit + edit_box::FOCUSED)? == 0
        || m.u8(edit + DISABLED)? != 0
    {
        return Ok(None);
    }
    let text = m.ptr(edit + edit_box::TEXT_NODE)?;
    Ok((text != 0 && m.ptr(text + text_renderer::OWNER)? == edit).then_some(edit))
}

pub(super) fn advance(m: &Memory, scene: &Scene) -> Result<bool> {
    let Some(edit) = focused(m, scene.manager)? else { return Ok(false) };
    let timer = m.ptr(edit + TIMER)?;
    let node = m.ptr(edit + edit_box::CARET_SPRITE)?;
    if timer == 0 || m.ptr(timer)? != m.at(CLOCK) || node == 0 || m.ptr(node)? != m.at(classes::IMAGE) {
        return Ok(false);
    }
    // The ordinary cursor is lazy. Show and Hide must balance its texture
    // references under the presentation and texture locks. Exclude animated
    // types whose load can rebuild effects and invoke animation callbacks.
    let sprite = m.ptr(node + dimensions::IMAGE_SPRITE)?;
    if sprite == 0 || m.ptr(sprite)? != m.at(classes::IMAGE_TYPE) || m.u64(sprite + dimensions::CACHED_SIZE)? == 0 || !dimensions::static_sprite(m, sprite)? {
        return Ok(false);
    }
    let before = m.u8(edit + SHOWN)?;
    BLINK.call(m, [edit])?;
    Ok(m.u8(edit + SHOWN)? != before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::gui::sprite_type,
        test_image::{Image, Object},
    };
    use eu4_harmony_core_render::input::GuiPos;

    extern "C" fn show(edit: usize) -> usize {
        (Memory { base: 0 }).write(edit + SHOWN, &[1]).unwrap();
        0
    }

    #[test]
    fn only_a_live_focused_editor_can_advance_and_only_a_transition_invalidates() {
        let image = Image::new();
        image.function(BLINK.rva(), show as *const ());
        let m = image.memory();
        let sprite = Object::new(0x290).u64(0, m.at(classes::IMAGE_TYPE) as u64).u8(sprite_type::LAZY, 1).i32(sprite_type::TEXTURE, -1);
        let node = Object::new(0x1c0).u64(0, m.at(classes::IMAGE) as u64).u64(dimensions::IMAGE_SPRITE, sprite.at() as u64);
        let edit = Object::new(0x280)
            .u64(0, m.at(classes::EDIT_BOX) as u64)
            .u8(element::VISIBLE, 1)
            .u8(edit_box::FOCUSED, 1)
            .u64(edit_box::LISTENER, m.at(classes::EDIT_BOX_LISTENER) as u64)
            .u64(edit_box::CARET_SPRITE, node.at() as u64)
            .points_to(TIMER, Object::new(8).u64(0, m.at(CLOCK) as u64));
        let text = Object::new(0x120).u64(text_renderer::OWNER, edit.at() as u64);
        edit.set(edit_box::TEXT_NODE, &text.at().to_le_bytes());
        let manager = Object::new(0x218).u64(FOCUS, edit.at() as u64);
        let scene = Scene { manager: manager.at(), scene: 0, gui_cursor: GuiPos::new(0, 0) };
        assert!(!advance(m, &scene).unwrap());
        manager.set(manager::FOCUSED_LISTENER, &(edit.at() + edit_box::LISTENER).to_le_bytes());
        for field in [element::DEAD, element::VISIBLE, edit_box::FOCUSED, DISABLED] {
            let old = m.u8(edit.at() + field).unwrap();
            edit.set(field, &[old ^ 1]);
            assert!(!advance(m, &scene).unwrap());
            edit.set(field, &[old]);
        }
        assert!(!advance(m, &scene).unwrap());
        sprite.set(dimensions::CACHED_SIZE, &32usize.to_le_bytes());
        sprite.set(dimensions::ANIMATIONS + 8, &152usize.to_le_bytes());
        assert!(!advance(m, &scene).unwrap());
        sprite.set(dimensions::ANIMATIONS + 8, &0usize.to_le_bytes());
        assert!(advance(m, &scene).unwrap());
        assert!(!advance(m, &scene).unwrap());
    }
}
