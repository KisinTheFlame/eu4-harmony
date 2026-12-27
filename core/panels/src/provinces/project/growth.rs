use super::*;
use eu4_harmony_core_native::objects::gui::checkbox;
use panels::widgets::Button;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::TOGGLE, GuiElement::SHOW, 0x152d460, "Show a settlement growth toggle"),
        Point::method(classes::TOGGLE, GuiElement::HIDE, 0x152d480, "Hide a settlement growth toggle"),
    ]
}

fn visibility(w: &WidgetPass, button: Button, show: bool) -> Result<()> {
    if w.m.ptr(button.0)? != w.m.at(classes::TOGGLE) {
        return w.scripted(button.0, show);
    }
    // A hidden toggle ignores Show until the hidden flag is cleared.
    w.check()?;
    w.m.write(button.0 + checkbox::HIDDEN, &[u8::from(!show)])?;
    w.visible(button.0, show)
}

impl Pass<'_, '_> {
    pub(super) fn settlement_growth(&mut self, root: usize) -> Result<()> {
        let action = self.page.choices.iter().map(|c| c.action).find(|a| matches!(a, Action::SettlementGrowth { .. }));
        let checked = matches!(action, Some(Action::SettlementGrowth { start: Some(_) }));
        let name = c"settlement_growth_checkbox";
        let node = if let Some(action) = action { choice_node(self.page, name, action)? } else { ButtonNode::new(name, Click::Inactive, TipSpec::Empty) };
        let checkbox = CheckboxNode::from_button(node, checked);
        self.at(root).paint_button(checkbox.0, |w, b| visibility(w, b, action.is_some()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn switching_provinces_clears_the_hidden_flag_before_showing_the_toggle() {
        extern "C" fn show(at: usize) {
            let m = Memory { base: 0 };
            if m.u8(at + checkbox::HIDDEN) == Ok(0) {
                m.write(at + GuiElement::VISIBLE, &[1]).unwrap();
            }
        }
        extern "C" fn hide(at: usize) {
            Memory { base: 0 }.write(at + GuiElement::VISIBLE, &[0]).unwrap();
        }
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image.u64(classes::TOGGLE + GuiElement::SHOW, show as *const () as u64).u64(classes::TOGGLE + GuiElement::HIDE, hide as *const () as u64);
        let toggle = Object::new(checkbox::HIDDEN + 1).u64(0, m.at(classes::TOGGLE) as u64);
        let pass = WidgetPass::new(m, &|| true);
        for visible in [true, false, true] {
            visibility(&pass, Button(toggle.at()), visible).unwrap();
            assert_eq!(m.u8(toggle.at() + GuiElement::VISIBLE), Ok(u8::from(visible)));
            assert_eq!(m.u8(toggle.at() + checkbox::HIDDEN), Ok(u8::from(!visible)));
        }
    }
}
