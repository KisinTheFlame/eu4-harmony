use super::*;
use eu4_harmony_core_domain::input::GuiPos;

struct Gauge {
    icon: GuiPos,
    label: GuiPos,
}

fn gauge(statists: GuiPos, monarchists: GuiPos, balance: i32) -> Gauge {
    let [x, y] = statists.xy();
    let half = (monarchists.xy()[0] - x) / 2;
    let span = half - 32;
    // Native placement uses the full balance. Round toward zero only after
    // adding each control's origin to the floating-point displacement.
    let dx = balance as f32 / 1000.0 * span as f32;
    Gauge { icon: GuiPos::new((dx + (x + 20 + span) as f32) as i32, y - 3), label: GuiPos::new((dx + (x + half - 2) as f32) as i32, y + 2) }
}

impl View<'_, '_> {
    pub(super) fn states_general(&mut self, values: &data::StatesGeneral) -> Result<()> {
        let left = self.endpoint(c"statists", values.statists.sprite.as_bytes(), &values.statists.tip)?;
        let right = self.endpoint(c"monarchists", values.monarchists.sprite.as_bytes(), &values.monarchists.tip)?;
        let mut label = LabelNode::new(c"current_value", Some(values.value.as_bytes()), &values.tip);
        if let Some((left, right)) = left.zip(right) {
            let positions = gauge(left, right, values.balance);
            let mut icon = IconNode::new(c"current_value_icon", TipSpec::Empty);
            icon.position = Some(positions.icon);
            self.image(icon)?;
            label.position = Some(positions.label);
        }
        self.field(label)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauge_uses_both_live_endpoints_and_the_unrounded_balance() {
        for (balance, x) in [(-1000, 63), (-1, 135), (0, 136), (1000, 209)] {
            let position = gauge(GuiPos::new(43, 10), GuiPos::new(254, 5), balance);
            assert_eq!(position.icon.xy(), [x, 7]);
            assert_eq!(position.label.xy(), [x + 10, 12]);
        }
        let shifted = gauge(GuiPos::new(-20, 70), GuiPos::new(380, 90), 500);
        assert_eq!(shifted.icon.xy(), [252, 67]);
        assert_eq!(shifted.label.xy(), [262, 72]);
    }
}
