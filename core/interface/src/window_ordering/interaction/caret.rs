//! Advance only the edit box's native blink. The other half of the edit
//! tick measures text and positions the IME, and belongs to normal input.
use super::{Scene, FOCUS};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::classes, GuiEditBox, GuiElement, GuiManager, GuiTextRenderer},
    points::{GameFunction, Point},
};

use eu4_harmony_core_render::drawing::resources::sprite::{self, Operation};

const SHOWN: usize = 0x270;
const TIMER: usize = 0x278;
const CLOCK: usize = 0x1d9de50;
const BLINK: GameFunction<1> = GameFunction::at(0x1534b10);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::EDIT_BOX, 0x40, 0x1534ad0, "edit box input tick"),
        Point::keep(0x1535256, "80 b9 61 02 00 00 00", "disabled edit box").uses(&[GuiEditBox::READ_ONLY]),
        Point::keep(BLINK, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8b 89 78 02 00 00", "blink the edit box caret").uses(&[TIMER]),
        Point::keep(0x1534b6d, "3a 9f 70 02 00 00 74 25 48 8b 8f f0 01 00 00 88 9f 70 02 00 00", "caret visibility transition")
            .uses(&[SHOWN, GuiEditBox::CARET_SPRITE]),
        Point::keep(0x15e4c90, "48 8d 05 b9 91 7b 00", "performance counter timer").uses(&[CLOCK]),
        Point::method(CLOCK, 8, 0x15e4ea0, "start the caret timer"),
        Point::method(CLOCK, 0x10, 0x15e4ed0, "stop the caret timer"),
        Point::method(CLOCK, 0x28, 0x15e4f00, "elapsed caret time"),
    ]
}

fn focused(m: &Memory, manager: usize) -> Result<Option<usize>> {
    let edit = m.ptr(manager + FOCUS)?;
    // The keyboard listener can outlive focus. Check both links and the
    // owning element afresh before following any of its graphical state.
    if edit == 0
        || m.ptr(manager + GuiManager::FOCUSED_LISTENER)? != edit + GuiEditBox::LISTENER
        || m.ptr(edit)? != m.at(classes::EDIT_BOX)
        || m.ptr(edit + GuiEditBox::LISTENER)? != m.at(classes::EDIT_BOX_LISTENER)
        || m.u8(edit + GuiElement::DEAD)? != 0
        || m.u8(edit + GuiElement::VISIBLE)? == 0
        || m.u8(edit + GuiEditBox::FOCUSED)? == 0
        || m.u8(edit + GuiEditBox::READ_ONLY)? != 0
    {
        return Ok(None);
    }
    let text = m.ptr(edit + GuiEditBox::TEXT_NODE)?;
    Ok((text != 0 && m.ptr(text + GuiTextRenderer::OWNER)? == edit).then_some(edit))
}

pub(super) fn advance(m: &Memory, scene: &Scene) -> Result<bool> {
    let Some(edit) = focused(m, scene.manager)? else { return Ok(false) };
    let timer = m.ptr(edit + TIMER)?;
    let node = m.ptr(edit + GuiEditBox::CARET_SPRITE)?;
    if timer == 0 || m.ptr(timer)? != m.at(CLOCK) || !sprite::check(m, node, Operation::Blink)?.ready() {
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
        objects::SpriteType,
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
        let sprite = Object::new(0x290).u64(0, m.at(classes::IMAGE_TYPE) as u64).u8(SpriteType::LAZY, 1).i32(SpriteType::TEXTURE, -1);
        let node = Object::new(0x1c0).u64(0, m.at(classes::IMAGE) as u64).u64(0x1b8, sprite.at() as u64);
        let edit = Object::new(0x280)
            .u64(0, m.at(classes::EDIT_BOX) as u64)
            .u8(GuiElement::VISIBLE, 1)
            .u8(GuiEditBox::FOCUSED, 1)
            .u64(GuiEditBox::LISTENER, m.at(classes::EDIT_BOX_LISTENER) as u64)
            .u64(GuiEditBox::CARET_SPRITE, node.at() as u64)
            .points_to(TIMER, Object::new(8).u64(0, m.at(CLOCK) as u64));
        let text = Object::new(0x120).u64(GuiTextRenderer::OWNER, edit.at() as u64);
        edit.set(GuiEditBox::TEXT_NODE, &text.at().to_le_bytes());
        let manager = Object::new(0x218).u64(FOCUS, edit.at() as u64);
        let scene = Scene { manager: manager.at(), scene: 0, gui_cursor: GuiPos::new(0, 0) };
        assert!(!advance(m, &scene).unwrap());
        manager.set(GuiManager::FOCUSED_LISTENER, &(edit.at() + GuiEditBox::LISTENER).to_le_bytes());
        for field in [GuiElement::DEAD, GuiElement::VISIBLE, GuiEditBox::FOCUSED, GuiEditBox::READ_ONLY] {
            let old = m.u8(edit.at() + field).unwrap();
            edit.set(field, &[old ^ 1]);
            assert!(!advance(m, &scene).unwrap());
            edit.set(field, &[old]);
        }
        assert!(!advance(m, &scene).unwrap());
        sprite.set(0xa8, &32usize.to_le_bytes());
        assert!(advance(m, &scene).unwrap());
        assert!(!advance(m, &scene).unwrap());
    }
}
