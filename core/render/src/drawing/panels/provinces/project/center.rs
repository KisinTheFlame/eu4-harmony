use super::*;
use eu4_harmony_core_native::objects::GuiButton;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1392112, "ff 90 68 01 00 00", "Allow a center of trade upgrade").uses(&[GuiButton::SET_LEFT_CLICK]),
        Point::keep(0x1392129, "ff 90 70 01 00 00", "Allow a center of trade downgrade").uses(&[GuiButton::SET_RIGHT_CLICK]),
    ]
}

impl Pass<'_> {
    pub(super) fn trade_center(&mut self, host: &mut Host, general: usize) -> Result<()> {
        if general == 0 {
            return Ok(());
        }
        let sprite = self.page.values.iter().find(|(f, _)| *f == CenterSprite).map(|(_, name)| name);
        let button = self.w.button(general, c"center_of_trade_button")?;
        let icon = self.w.icon(general, c"center_of_trade_icon")?;
        if host.center_sprite.as_ref() != sprite {
            if let Some(name) = sprite {
                // Attaching even the default inland sprite clears the explicit
                // frame. A new host must do this once for both controls.
                for at in [button.map(|b| b.0), icon.map(|i| i.0)].into_iter().flatten() {
                    game_string::with_string(self.w.m, name.as_bytes(), |s| self.w.set(at, geography::SET_TERRAIN, &[at, s]))?;
                }
            }
            host.center_sprite = sprite.cloned();
        }
        let mut active = false;
        if let Some(button) = button {
            let id = DisplayedObjectId::from_addr(button.0);
            let mut up = false;
            let mut down = false;
            for choice in &self.page.choices {
                let (Some(command), Some(prompt)) = (&choice.command, &choice.confirm) else { continue };
                match choice.action {
                    Action::CenterUpgrade(_) => {
                        up = true;
                        self.wanted.insert(id, Intent::Order(command.clone(), Some(prompt.clone())));
                    }
                    Action::CenterDowngrade(_) => {
                        down = true;
                        self.right_clicks
                            .insert(id, RightClick::Downgrade { actor: self.page.actor, command: Box::new(command.clone()), prompt: prompt.clone() });
                    }
                    _ => {}
                }
            }
            active = up || down;
            self.w.set(button.0, GuiButton::SET_LEFT_CLICK, &[button.0, usize::from(up)])?;
            self.w.set(button.0, GuiButton::SET_RIGHT_CLICK, &[button.0, usize::from(down)])?;
            self.w.enabled(button, active)?;
            self.w.scripted(button.0, active)?;
            if active {
                self.button_tip(button.0, TradeCenter);
            }
        }
        if let Some(icon) = icon {
            let show = sprite.is_some() && !active;
            self.w.scripted(icon.0, show)?;
            if show {
                self.button_tip(icon.0, TradeCenter);
            }
        }
        Ok(())
    }
}
