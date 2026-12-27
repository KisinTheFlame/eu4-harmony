use super::*;

// Vanilla's icon marks the current country as the target. Layouts which
// supply a target shield use the icon as the vacant shield instead.
fn icon_tip(state: &data::Revolution, has_shield: bool) -> Option<&data::Tip> {
    if has_shield {
        (state.target.is_none() && !state.target_tip.is_empty()).then_some(&state.target_tip)
    } else {
        state.player_tip.as_ref()
    }
}

impl View<'_> {
    pub(super) fn revolution(&mut self, idler: usize, root: usize, state: &data::Revolution) -> Result<()> {
        if let Some(icon) = self.widgets.icon(root, c"claim_revolution_icon")? {
            self.widgets.visible(icon.0, false)?;
        }
        self.button(root, c"claim_revolution_button", state.claim.as_ref())?;
        if state.claim.is_none() {
            if let Some(button) = self.widgets.button(root, c"claim_revolution_button")? {
                self.widgets.enabled(button, false)?;
            }
        }
        let shield = self.widgets.button_or_shield(root, c"revolution_target_shield")?;
        if let Some(button) = shield {
            match state.target {
                Some(tag) if self.widgets.country_shield(idler, button, tag, true)? => {
                    self.widgets.enabled(button, true)?;
                    self.bind(button.0, Intent::Diplomacy(tag));
                    self.tips.tip(button.0, &state.target_tip);
                }
                _ => self.widgets.visible(button.0, false)?,
            }
        }
        if let Some(icon) = self.widgets.icon(root, c"revolution_target_icon")? {
            let tip = icon_tip(state, shield.is_some());
            self.widgets.scripted(icon.0, tip.is_some())?;
            if let Some(tip) = tip {
                self.tips.tip(icon.0, tip);
            }
        }
        let spread = state.spread.as_ref();
        if let Some(button) = self.widgets.button(root, c"revolution_spread_button")? {
            let action = spread.map(|s| &s.embrace).filter(|a| a.enabled);
            self.widgets.scripted(button.0, action.is_some())?;
            if let Some(action) = action {
                self.bind_button(button, action)?;
            }
        }
        if let Some(icon) = self.widgets.icon(root, c"revolution_spread_icon")? {
            let action = spread.map(|s| &s.embrace).filter(|a| !a.enabled);
            self.widgets.scripted(icon.0, action.is_some())?;
            if let Some(action) = action {
                self.tips.pair(icon.0, &action.tooltip, &action.delayed);
            }
        }
        if let Some(frame) = self.widgets.icon(root, c"revolution_spread_frame")? {
            self.widgets.scripted(frame.0, spread.is_some())?;
        }
        for (name, good) in [(c"revolution_spread_good_bar", true), (c"revolution_spread_bad_bar", false)] {
            if let Some(icon) = self.widgets.icon(root, name)? {
                let bar = spread.filter(|s| s.revolutionary == good).map(|s| &s.bar);
                self.widgets.scripted(icon.0, bar.is_some())?;
                if let Some(bar) = bar {
                    self.widgets.set(icon.0, pages::PROGRESS, &[icon.0, bar.percent as usize])?;
                    self.tips.tip(icon.0, &bar.tip);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_icon_tracks_ownership_in_vanilla_and_vacancy_beside_a_shield() {
        let mut state = data::Revolution { spread: None, claim: None, target: None, player_tip: None, target_tip: data::Tip::default() };
        assert!(icon_tip(&state, true).is_none());
        state.target_tip = GameText::from_bytes(b"vacant").unwrap().into();
        assert_eq!(icon_tip(&state, true), Some(&state.target_tip));
        assert!(icon_tip(&state, false).is_none());
        state.target = Some(Tag(0x0100_0007_0041_5246));
        assert!(icon_tip(&state, true).is_none());
        assert!(icon_tip(&state, false).is_none());
        state.player_tip = Some(GameText::from_bytes(b"own").unwrap().into());
        assert_eq!(icon_tip(&state, false), state.player_tip.as_ref());
        assert!(icon_tip(&state, true).is_none());
    }
}
