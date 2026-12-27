use super::*;
use eu4_harmony_core_native::{game_string, objects::gui::VTABLE_COLOR};

use panels::foreign::CAPTION;
const TINT: usize = 0xf0;
const RED: usize = 0x1fc2374;
const GREEN: usize = 0x1fc2370;
const BLUE: usize = 0x1fc236c;

pub(in super::super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x12c347a, "48 8b 08 48 8b 99 90 02 00 00", "Set a bribe button caption").uses(&[CAPTION]),
        Point::keep(0x12c2a8c, "f3 0f 10 25 e0 f8 cf 00 f3 0f 10 15 d4 f8 cf 00 f3 0f 10 1d c8 f8 cf 00", "Seat banner RGB channels").uses(&[RED, GREEN, BLUE]),
        Point::keep(0x12c2ae9, "c7 44 24 28 65 01 00 00 4c 8d 05 a8 61 98 00", "Seat banner color class and kind").uses(&[VTABLE_COLOR]),
        Point::keep(0x12c2b27, "ff 90 f0 00 00 00", "Apply seat banner color").uses(&[TINT]),
    ]
}

#[repr(C)]
struct BannerColor {
    vtable: usize,
    kind: u32,
    reserved: u32,
    rgba: [f32; 4],
    white: u8,
}

impl BannerColor {
    fn read(m: &Memory) -> Result<Self> {
        let channel = |rva| m.u32(m.at(rva)).map(f32::from_bits);
        let (r, g, b) = (channel(RED)?, channel(GREEN)?, channel(BLUE)?);
        // The constructor tests all three raw values before normalizing them.
        Ok(Self {
            vtable: m.at(VTABLE_COLOR),
            kind: 0x165,
            reserved: 0,
            rgba: [r / 255.0, g / 255.0, b / 255.0, 1.0],
            white: u8::from(r > 0.999 && g > 0.999 && b > 0.999),
        })
    }
}

impl Mechanic<'_, '_> {
    pub(super) fn parliament(&mut self, p: &Page) -> Result<()> {
        let tip = |name| field(&p.tips, name);
        self.label(c"title", &p.breakdown)?;
        for (name, show, text, help) in [
            (c"current_issue", p.debating, Some(&p.title), None),
            (c"current_issue_effect", p.debating, Some(&p.description), None),
            (c"enacted_modifiers_label", p.enacted, Some(&p.parliament.enacted_title), None),
            (c"enacted_modifiers_effect", p.enacted, Some(&p.parliament.enacted_effect), None),
            (c"chance_to_win", p.debating, Some(&p.value), Some(Field::DebateWin)),
            (c"chance_to_end", p.debating, Some(&p.secondary), Some(Field::DebateEnd)),
            (c"chance_to_win_label", p.debating, None, Some(Field::DebateWin)),
            (c"chance_to_end_label", p.debating, None, Some(Field::DebateEnd)),
        ] {
            self.field(LabelNode::new(name, text.map(GameText::as_bytes), help.map(tip)).show(Visibility::Scripted(show)))?;
        }
        for (name, show) in [(c"present_debate_slot", p.debating), (c"previous_debate_slot", p.enacted)] {
            self.image(IconNode::new(name, TipSpec::Empty).show(Visibility::Scripted(show)))?;
        }
        self.button(ButtonNode::new(c"start_issue", Click::Inactive, tip(Field::StartDebate)).show(Visibility::Scripted(!p.debating)))?;
        self.label(c"num_seats", &p.growth)?;
        self.entries(p, Group::Seats, ListSpec::list(b"seats_listbox"), b"seat_entry")?;
        let parent = self.host_id();
        let name = b"select_new_issue_window";
        if let Some(mut child) = self.picker(name, c"start_issue", p.can_start, false)? {
            child.label(c"title", &p.parliament.picker_title)?;
            child.local(c"back", Local::Child { parent, name, next: Subpanel::Closed }, TipSpec::Empty)?;
            child.entries(p, Group::Issues, ListSpec::list(b"list"), b"new_issue_entry")?;
        }
        Ok(())
    }

    pub(super) fn issue_row(&mut self, picker: HostWindowId, row: &Row) -> Result<()> {
        self.label(c"name", &row.name)?;
        self.label(c"effect", &row.detail)?;
        self.button(ButtonNode::new(c"select_button", click(select(self.actor(), &row.choice, picker, None)), &row.choice))?;
        Ok(())
    }

    pub(super) fn seat_row(&mut self, row: &Row) -> Result<()> {
        self.label(c"province", &row.name)?;
        self.paint(IconNode::new(c"seat_banner", TipSpec::Empty), |w, icon| {
            let color = BannerColor::read(w.m)?;
            w.set(icon.0, TINT, &[icon.0, &raw const color as usize])
        })?;
        self.image(IconNode::new(c"is_backing", field(&row.tips, Field::SeatBacking)))?;
        // Supporting seats keep a disabled second frame. The native caption
        // call passes a zero font argument to retain the template's font.
        let mut node = choice(c"bribe_button", self.actor(), &row.choice).show(Visibility::RowScripted(row.applicable));
        node.frame = row.applicable.then_some(1 + i32::from(row.selected));
        self.paint_button(node, |w, b| {
            if row.applicable {
                game_string::with_string(w.m, row.value.as_bytes(), |caption| w.set(b.0, CAPTION, &[b.0, caption, 0]))?;
            }
            Ok(())
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Image;

    #[test]
    fn seat_tint_uses_the_native_channel_order_and_tests_raw_values() {
        let image = Image::new();
        image.i32(RED, 60f32.to_bits() as i32).i32(GREEN, 117f32.to_bits() as i32).i32(BLUE, 165f32.to_bits() as i32);
        let color = BannerColor::read(image.memory()).unwrap();
        assert_eq!(color.rgba, [60.0 / 255.0, 117.0 / 255.0, 165.0 / 255.0, 1.0]);
        assert_eq!(color.white, 1);
    }
}
