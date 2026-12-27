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

impl View<'_, '_> {
    pub(super) fn revolution(&mut self, state: &data::Revolution) -> Result<()> {
        use Visibility::*;
        self.image(IconNode::new(c"claim_revolution_icon", TipSpec::Empty).show(Element(false)))?;
        self.button(ButtonNode::action(c"claim_revolution_button", state.claim.as_ref()).hidden(HiddenEnablement::ForceDisabled))?;
        let click = state.target.map_or(Click::Inactive, |tag| Click::Action { enabled: true, intent: Intent::Diplomacy(tag) });
        let shield = self.button(ButtonNode::new(c"revolution_target_shield", click, &state.target_tip).shield(state.target, true))?;
        let tip = icon_tip(state, shield);
        self.image(IconNode::new(c"revolution_target_icon", tip).show(Scripted(tip.is_some())))?;
        let spread = state.spread.as_ref();
        let embrace = spread.map(|s| &s.embrace);
        let action = embrace.filter(|a| a.enabled);
        self.button(ButtonNode::action(c"revolution_spread_button", action).show(Scripted(action.is_some())))?;
        let disabled = embrace.filter(|a| !a.enabled);
        self.image(IconNode::new(c"revolution_spread_icon", disabled.map(PanelAction::tip)).show(Scripted(disabled.is_some())))?;
        self.image(IconNode::new(c"revolution_spread_frame", TipSpec::Empty).show(Scripted(spread.is_some())))?;
        for (name, good) in [(c"revolution_spread_good_bar", true), (c"revolution_spread_bad_bar", false)] {
            let bar = spread.filter(|s| s.revolutionary == good).map(|s| &s.bar);
            self.image(IconNode::new(name, bar.map(|b| &b.tip)).show(Scripted(bar.is_some())).progress(bar.map(|b| b.percent)))?;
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
