use super::*;
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::{
    game_string,
    objects::{
        gui::{classes, positions},
        GuiElement,
    },
    points::GameFunction,
};
use panels::widgets::LABEL_POS;

const ROWS_SIZE: GameFunction<2> = GameFunction::at(0x13b3850);
const LIST_SIZE: usize = 0x270;
const SPRITE_NAME: usize = 0x2b8;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(ROWS_SIZE, "40 56 57 41 56 48 83 ec 20 83 b9 f0 00 00 00 00", "Measure government mechanic rows"),
        Point::keep(0x13b59b5, "48 8b 87 70 02 00 00", "Government mechanics list size").uses(&[LIST_SIZE]),
        Point::keep(0x13b5a99, "8b 83 e0 00 00 00 89 45 67 8b 83 e4 00 00 00", "Government mechanics list anchor").uses(&[positions::VALUE]),
        Point::method(classes::SMOOTH_LIST_BOX, GuiListBox::SET_POSITION, 0x1584c10, "Place the government mechanics list"),
        Point::method(classes::ICON, SPRITE_NAME, 0x15862e0, "Read the States General side sprite"),
        Point::keep(0xf3e2aa, "41 ff 90 98 00 00 00", "Read States General endpoint positions").uses(&[GuiElement::PLACED]),
        Point::keep(0xf3e31e, "41 ff 90 88 02 00 00", "Place the States General indicator").uses(&[GuiElement::PLACE]),
        Point::keep(0xf3e364, "ff 90 60 02 00 00", "Place the States General balance").uses(&[LABEL_POS]),
    ]
}

fn packed(position: GuiPos) -> usize {
    let [x, y] = position.xy();
    x as u32 as usize | ((y as u32 as usize) << 32)
}

fn centered(anchor: GuiPos, viewport: i32, content: i32) -> GuiPos {
    let [x, y] = anchor.xy();
    // Each height is halved separately in the native layout.
    GuiPos::new(x, y + (viewport / 2 - content / 2).max(0))
}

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

impl View<'_> {
    pub(super) fn center_mechanics(&self, list: usize) -> Result<()> {
        let w = &self.widgets;
        let definition = panels::development::rows::template(w, b"specific_governments_list_position")?;
        if definition == 0 {
            return Ok(());
        }
        let origin = w.m.u64(definition + positions::VALUE)?;
        let anchor = GuiPos::new(origin as i32, (origin >> 32) as i32);
        let viewport = (w.m.u64(list + LIST_SIZE)? >> 32) as i32;
        let mut size = [0i32; 2];
        ROWS_SIZE.call(w.m, [list, size.as_mut_ptr() as usize])?;
        w.set(list, GuiListBox::SET_POSITION, &[list, packed(centered(anchor, viewport, size[1]))])
    }

    fn endpoint(&mut self, row: usize, key: &CStr, side: &data::StatesGeneralSide) -> Result<Option<GuiPos>> {
        let w = &self.widgets;
        let Some(icon) = w.icon(row, key)? else { return Ok(None) };
        let sprite = w.call(icon.0, SPRITE_NAME, &[icon.0])?;
        if sprite == 0 || game_string::read(w.m, sprite)? != side.sprite.as_bytes() {
            self.sprite(icon.0, side.sprite.as_bytes())?;
        }
        self.tips.tip(icon.0, &side.tip);
        let mut position = [0i32; 2];
        w.call(icon.0, GuiElement::PLACED, &[icon.0, position.as_mut_ptr() as usize])?;
        Ok(Some(GuiPos::from_raw(position)))
    }

    pub(super) fn states_general(&mut self, row: usize, values: &data::StatesGeneral) -> Result<()> {
        let left = self.endpoint(row, c"statists", &values.statists)?;
        let right = self.endpoint(row, c"monarchists", &values.monarchists)?;
        let w = &self.widgets;
        let label = w.label(row, c"current_value")?;
        if let Some(label) = label {
            w.text(label, values.value.as_bytes())?;
            self.tips.tip(label.0, &values.tip);
        }
        if let Some((left, right)) = left.zip(right) {
            let positions = gauge(left, right, values.balance);
            if let Some(icon) = w.icon(row, c"current_value_icon")? {
                w.set(icon.0, GuiElement::PLACE, &[icon.0, packed(positions.icon)])?;
            }
            if let Some(label) = label {
                let pos = positions.label.xy();
                w.set(label.0, LABEL_POS, &[label.0, pos.as_ptr() as usize])?;
            }
        }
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

    #[test]
    fn centering_uses_the_named_anchor_even_when_the_list_starts_to_scroll() {
        let anchor = GuiPos::new(32, 230);
        assert_eq!(centered(anchor, 122, 50).xy(), [32, 266]);
        assert_eq!(centered(anchor, 122, 51).xy(), [32, 266]);
        assert_eq!(centered(anchor, 122, 150), anchor);
    }
}
