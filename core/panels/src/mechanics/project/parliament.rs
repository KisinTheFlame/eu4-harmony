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

impl Pass<'_> {
    pub(super) fn issue_row(&mut self, picker: usize, root: usize, row: &Row) -> Result<()> {
        let empty = GameText::empty();
        self.label(root, c"name", &row.name, &empty)?;
        self.label(root, c"effect", &row.detail, &empty)?;
        if let Some(button) = self.w.button(root, c"select_button")? {
            self.w.enabled(button, row.choice.command.is_some())?;
            self.tips.tip(button.0, &row.choice);
            self.bind_choice(button.0, &row.choice, Some(picker));
        }
        Ok(())
    }

    pub(super) fn seat_row(&mut self, root: usize, row: &Row) -> Result<()> {
        self.label(root, c"province", &row.name, &GameText::empty())?;
        if let Some(icon) = self.w.icon(root, c"seat_banner")? {
            let color = BannerColor::read(self.w.m)?;
            self.w.set(icon.0, TINT, &[icon.0, &raw const color as usize])?;
        }
        if let Some(icon) = self.w.icon(root, c"is_backing")? {
            self.tips.tip(icon.0, field(&row.tips, Field::SeatBacking));
        }
        if let Some(button) = self.w.button(root, c"bribe_button")? {
            // Supporting seats keep a disabled button with the second frame.
            // Only the absence of a debate hides the button altogether.
            self.w.row_scripted(root, button.0, row.applicable)?;
            if row.applicable {
                self.w.enabled(button, row.choice.command.is_some())?;
                self.w.button_frame(button, if row.selected { 2 } else { 1 })?;
                game_string::with_string(self.w.m, row.value.as_bytes(), |caption| self.w.set(button.0, CAPTION, &[button.0, caption, 0]))?;
                self.tips.tip(button.0, &row.choice);
                self.bind_choice(button.0, &row.choice, None);
            }
        }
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
