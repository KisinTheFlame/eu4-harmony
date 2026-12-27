//! These are three permanent buttons. The category selects a list of
//! candidates. Only the simulation knows the church vector index to replace.
use super::*;
use eu4_harmony_core_domain::internal::aspects::Slot;

pub(super) const BUTTONS: [&CStr; 3] = [c"adm_aspect", c"dip_aspect", c"mil_aspect"];
const SET_CATEGORY: usize = 0x130;
const STATE: usize = 0x258;
const SET_STATE: usize = 0x260;
const SET_IMAGE: usize = 0x2a8;
const SET_SPRITE: usize = 0x2b0;
const SET_SCALE: usize = 0x2e8;

pub(in crate::internal) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xff9151, "ff 93 a8 02 00 00 49 8b 06 0f 28 cf 49 8b ce ff 90 e8 02 00 00", "Set the active aspect image and scale")
            .uses(&[SET_IMAGE, SET_SCALE]),
        Point::keep(0xff9227, "ff 93 b0 02 00 00", "Set the empty aspect sprite").uses(&[SET_SPRITE]),
        Point::keep(0xff926b, "49 8b 06 0f 28 ce 49 8b ce ff 90 e8 02 00 00", "Restore the empty aspect scale").uses(&[SET_SCALE]),
        Point::keep(
            0xff92bc,
            "49 8b 06 8b d5 49 8b ce ff 90 30 01 00 00 49 8b 06 48 8b 90 58 02 00 00 49 8b ce ff d2",
            "Set the aspect category and read button state",
        )
        .uses(&[SET_CATEGORY, STATE]),
        Point::keep(0xff92f7, "ff 90 60 02 00 00", "Update the aspect button state").uses(&[SET_STATE]),
        Point::method(classes::BUTTON, SET_CATEGORY, 0x15aed40, "Set the category on a button and its image"),
        Point::method(classes::BUTTON, STATE, 0x1148250, "Read a button's visual state"),
        Point::method(classes::BUTTON, SET_STATE, 0x1593720, "Set a button's visual state"),
        Point::method(classes::BUTTON, SET_IMAGE, 0x15addf0, "Replace a button's image"),
        Point::method(classes::BUTTON, SET_SPRITE, 0x15ad950, "Replace a button's sprite"),
        Point::method(classes::BUTTON, SET_SCALE, 0x15aee60, "Set a button's image scale"),
    ]
}

impl View<'_, '_> {
    pub(super) fn jewish_aspects(&mut self, church: &Church) -> Result<()> {
        for (category, name) in BUTTONS.into_iter().enumerate() {
            let Some(slot) = church.slots.get(category) else {
                if self.widgets().button(self.window().addr(), name)?.is_some() {
                    return Err("missing church aspect category".into());
                }
                continue;
            };
            let action = if slot.available { Click::Bound(Local::JewishAspect(category).into()) } else { Click::Inactive };
            let mut node = ButtonNode::new(name, action, &slot.choice);
            if slot.empty {
                node = node.sprite(slot.texture.as_bytes());
            }
            self.paint_button(node, |w, button| {
                if !slot.empty {
                    panels::development::icons::aspect_texture(w, button.0, slot.texture.as_bytes())?;
                }
                project_button(w, button, category, slot)
            })?;
        }
        self.command(c"celebrate", &church.celebrate)
    }
}

fn project_button(w: &WidgetPass, button: Button, category: usize, slot: &Slot) -> Result<()> {
    w.set_f32(button.0, SET_SCALE, if slot.empty { 1.0 } else { 0.75 })?;
    w.enabled(button, slot.available)?;
    w.set(button.0, SET_CATEGORY, &[button.0, category])?;
    // Leave hover and press states intact when the button remains enabled.
    let disabled = w.call(button.0, STATE, &[button.0])? as i32 == 3;
    if disabled == slot.available {
        panels::development::icons::tint(w, button.0, slot.available)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jewish_categories_keep_definition_order_and_cannot_open_other_churches() {
        let candidates = [Some(1), None, Some(0), Some(1), Some(2)]
            .into_iter()
            .enumerate()
            .map(|(id, category)| AspectRow {
                id: id as u64,
                category,
                texture: GameText::empty(),
                description: Tip::default(),
                effect: GameText::empty(),
                pick: Choice::default(),
                add: None,
            })
            .collect::<Vec<_>>();
        let mut selection = Selection::default();
        for (category, expected) in [vec![2], vec![0, 3], vec![4]].into_iter().enumerate() {
            selection.apply(Local::JewishAspect(category));
            let filter = AspectFilter::selected(Rite::Jewish, selection.popup).unwrap();
            assert_eq!(filter.rows(&candidates).into_iter().map(|row| row.id).collect::<Vec<_>>(), expected);
            assert_eq!(AspectFilter::selected(Rite::Aspect, selection.popup), None);
            assert_eq!(AspectFilter::selected(Rite::Anglican, selection.popup), None);
            selection.apply(Local::Back);
            assert_eq!(AspectFilter::selected(Rite::Jewish, selection.popup), None);
        }
        for kind in [Rite::Aspect, Rite::Anglican] {
            selection.apply(Local::Rite(kind));
            assert_eq!(AspectFilter::selected(Rite::Jewish, selection.popup), None);
            assert_eq!(AspectFilter::selected(kind, selection.popup).unwrap().rows(&candidates).len(), candidates.len());
        }
    }

    #[test]
    fn a_reused_button_restores_scale_and_keeps_hover_when_available() {
        use eu4_harmony_core_native::test_image::Image;
        #[repr(C)]
        struct TestButton {
            class: usize,
            category: usize,
            enabled: usize,
            state: usize,
            scale: f32,
        }
        extern "C" fn category(button: &mut TestButton, category: usize) {
            button.category = category;
        }
        extern "C" fn enable(button: &mut TestButton, enabled: usize) {
            button.enabled = enabled;
        }
        extern "C" fn state(button: &TestButton) -> usize {
            button.state
        }
        extern "C" fn tint(button: &mut TestButton, state: usize) {
            button.state = state;
        }
        extern "C" fn scale(button: &mut TestButton, scale: f32) {
            button.scale = scale;
        }
        let image = Image::new();
        let w = WidgetPass::new(image.memory(), &|| true);
        image
            .u64(classes::BUTTON + SET_CATEGORY, category as *const () as u64)
            .u64(classes::BUTTON + GuiElement::ENABLE, enable as *const () as u64)
            .u64(classes::BUTTON + STATE, state as *const () as u64)
            .u64(classes::BUTTON + SET_STATE, tint as *const () as u64)
            .u64(classes::BUTTON + SET_SCALE, scale as *const () as u64);
        let mut test = TestButton { class: w.m.at(classes::BUTTON), category: 0, enabled: 1, state: 1, scale: 1.0 };
        let button = Button(&raw mut test as usize);
        let mut slot = Slot { empty: false, available: true, texture: GameText::empty(), choice: Choice::default(), remove: None };
        project_button(&w, button, 2, &slot).unwrap();
        assert_eq!((test.category, test.enabled, test.state, test.scale), (2, 1, 1, 0.75));
        slot.available = false;
        project_button(&w, button, 2, &slot).unwrap();
        assert_eq!((test.enabled, test.state), (0, 3));
        slot.available = true;
        slot.empty = true;
        project_button(&w, button, 2, &slot).unwrap();
        assert_eq!((test.enabled, test.state, test.scale), (1, 0, 1.0));
    }
}
