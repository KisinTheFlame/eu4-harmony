use super::*;
use panels::widgets::Button;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x13cf0a1, "ff 90 e8 00 00 00", "Find active trade companies").uses(&[GuiWindow::FIND_OVERLAPPING_BOX]),
        Point::keep(0x13cf107, "ff 90 78 02 00 00", "Clear previous trade companies").uses(&[overlapping::CLEAR]),
        Point::keep(0x13cf15d, "48 8b b0 60 02 00 00", "Attach a trade company flag").uses(&[overlapping::ADD]),
        Point::keep(0x13cf5f6, "ff 90 a8 00 00 00", "Company assignment button frame").uses(&[GuiElement::FRAME]),
        Point::keep(0x13cf8ec, "ff 90 00 03 00 00", "Allow company assignment").uses(&[scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT]),
        Point::keep(0x13cf8f9, "ff 90 88 00 00 00", "Show company assignment").uses(&[GuiElement::SHOW]),
        Point::keep(0x13cf909, "ff 90 80 00 00 00", "Company assignment availability").uses(&[GuiElement::ENABLE]),
        Point::keep(0x13cf91c, "ff 90 f8 02 00 00", "Hide company assignment").uses(&[scripted::CTRL_SCRIPT_HIDE_SLOT]),
    ]
}

fn assignment(w: &WidgetPass, button: Button, action: Option<Action>) -> Result<()> {
    w.scripted(button.0, action.is_some())?;
    match action {
        Some(Action::JoinCompany) => w.button_frame(button, 3),
        Some(Action::LeaveCompany) => w.button_frame(button, 4),
        _ => w.enabled(button, false),
    }
}

impl Pass<'_, '_> {
    pub(super) fn companies(&mut self, root: usize) -> Result<()> {
        self.values(root, &[(c"tradecompany_region_label", CompanyRegion), (c"goods_produced_value", CompanyProduction)])?;
        self.icon_tip(root, c"trade_goods_size", CompanyProduction)?;
        let companies = &self.page.node_companies;
        let templates = vec![b"tradecompanies_item".as_slice(); companies.len()];
        let flags = c"active_tradecompanies";
        self.overlap(root, flags, &templates, |pass, row, i| {
            let company = &companies[i];
            pass.trade_shield(row, c"flag", company.owner, &company.tip)?;

            Ok(())
        })?;
        let box_at = self.w.overlapping_box(root, flags)?;
        if box_at != 0 {
            self.w.visible(box_at, true)?;
        }

        let name = c"add_trade_to_company_button";
        let Some(button) = self.w.button(root, name)? else { return Ok(()) };
        let choice = self.page.choices.iter().find(|c| matches!(c.action, Action::JoinCompany | Action::LeaveCompany));
        assignment(self.w, button, choice.map(|c| c.action))?;
        let node = match choice {
            Some(c) => choice_node(self.page, name, c.action)?.or_disabled(Intent::Disabled),
            None => ButtonNode::new(name, Click::Bound(Intent::Disabled), TipSpec::Empty),
        };
        self.scope.button_at(button, node, |_, _| Ok(()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::GuiButton,
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn a_reused_assignment_button_clears_scripted_hiding_and_changes_frames() {
        extern "C" fn hide(at: usize) {
            (Memory { base: 0 }).write(at + 8, &[1, 0]).unwrap();
        }
        extern "C" fn allow(at: usize) {
            (Memory { base: 0 }).write(at + 8, &[0]).unwrap();
        }
        extern "C" fn show(at: usize) {
            (Memory { base: 0 }).write(at + 9, &[1]).unwrap();
        }
        extern "C" fn enable(at: usize, state: u8) {
            (Memory { base: 0 }).write(at + 10, &[state]).unwrap();
        }
        extern "C" fn frame(at: usize, value: i32) {
            (Memory { base: 0 }).write(at + GuiButton::FRAME, &value.to_ne_bytes()).unwrap();
        }
        register_checked(&crate::testing::declared());
        let image = Image::new();
        image
            .u64(classes::BUTTON + scripted::CTRL_SCRIPT_HIDE_SLOT, hide as *const () as u64)
            .u64(classes::BUTTON + scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT, allow as *const () as u64)
            .u64(classes::BUTTON + GuiElement::SHOW, show as *const () as u64)
            .u64(classes::BUTTON + GuiElement::ENABLE, enable as *const () as u64)
            .u64(classes::BUTTON + GuiElement::FRAME, frame as *const () as u64);
        let m = image.memory();
        let control = Object::new(GuiButton::FRAME + 4).u64(0, m.at(classes::BUTTON) as u64).u8(10, 1);
        let button = Button(control.at());
        let w = WidgetPass::new(m, &|| true);
        assignment(&w, button, None).unwrap();
        assert_eq!(m.u8(button.0 + 8), Ok(1));
        assert_eq!(m.u8(button.0 + 9), Ok(0));
        assert_eq!(m.u8(button.0 + 10), Ok(0));
        for (action, expected) in [(Action::JoinCompany, 3), (Action::LeaveCompany, 4), (Action::JoinCompany, 3)] {
            assignment(&w, button, Some(action)).unwrap();
            assert_eq!(m.u8(button.0 + 8), Ok(0));
            assert_eq!(m.u8(button.0 + 9), Ok(1));
            assert_eq!(m.i32(button.0 + GuiButton::FRAME), Ok(expected));
        }
    }
}
