use super::*;
use data::GovernmentModifier;

const PER_BOX: usize = 7;
pub(super) fn points() -> Vec<Point> {
    vec![Point::keep(0xf3714d, "83 fe 07", "Government modifiers per box").uses(&[PER_BOX])]
}

fn template(item: &GovernmentModifier) -> &[u8] {
    match item {
        GovernmentModifier::Modifier { .. } => b"gov_view_modifier_entry",
        GovernmentModifier::Trade { .. } => b"gov_view_trade_goods_modifier_entry",
    }
}

impl View<'_, '_> {
    pub(super) fn modifier_boxes(&mut self, items: &[GovernmentModifier]) -> Result<()> {
        self.overlapping(
            "modifiers_box_",
            PER_BOX,
            items,
            |i, item| RowSpec::new(i, template(item)),
            |row, item| {
                let tip = match item {
                    GovernmentModifier::Modifier { tip, .. } | GovernmentModifier::Trade { tip, .. } => tip,
                };
                row.window_tip(tip);
                let icon = IconNode::new(c"icon", tip);
                row.image(match item {
                    GovernmentModifier::Modifier { texture, .. } => icon.texture(Some(texture.as_bytes())),
                    GovernmentModifier::Trade { frame, .. } => icon.frame(Some(*frame)),
                })?;
                row.image(IconNode::new(c"modifier_bg", tip))?;
                Ok(())
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::gui::{classes, overlapping},
        test_image::{Image, Object},
    };

    #[test]
    fn refresh_splits_mixed_entries_and_clears_unused_boxes() {
        extern "C" fn find(root: usize, key: *const std::ffi::c_char) -> usize {
            match unsafe { CStr::from_ptr(key) }.to_bytes() {
                b"modifiers_box_1" => root + 0x100,
                b"modifiers_box_2" => root + 0x200,
                _ => 0,
            }
        }
        extern "C" fn clear(at: usize) -> usize {
            unsafe { *((at + 8) as *mut u8) = 0 }
            0
        }
        extern "C" fn format(at: usize) -> usize {
            unsafe { *((at + 8) as *mut u8) += 10 }
            0
        }
        let image = Image::new();
        let m = image.memory();
        image
            .u64(classes::OVERLAPPING_BOX + overlapping::CLEAR, clear as *const () as u64)
            .u64(classes::OVERLAPPING_BOX + overlapping::FORMAT, format as *const () as u64);
        let root = Object::new(0x300)
            .points_to(0, Object::new(0x100).u64(GuiWindow::FIND_OVERLAPPING_BOX, find as *const () as u64))
            .u64(0x100, m.at(classes::OVERLAPPING_BOX) as u64)
            .u64(0x200, m.at(classes::OVERLAPPING_BOX) as u64);
        let mut items = vec![GovernmentModifier::Modifier { texture: GameText::empty(), tip: data::Tip::default() }; 6];
        items.extend((1..=10).map(|frame| GovernmentModifier::Trade { frame, tip: data::Tip::default() }));
        let w = WidgetPass::new(m, &|| true);
        for (n, counts) in [(16, [17, 17]), (8, [17, 11]), (7, [17, 0]), (0, [0, 0])] {
            let mut added = Vec::new();
            crate::reconciler::chunked(&w, root.at(), "modifiers_box_", PER_BOX, &items[..n], |at, group| {
                w.set(at, overlapping::CLEAR, &[at])?;
                added.extend(group.iter().map(template));
                m.write(at + 8, &[group.len() as u8])
            })
            .unwrap();
            assert_eq!([0x108, 0x208].map(|offset| m.u8(root.at() + offset).unwrap()), counts);
            assert_eq!(added.len(), n.min(14));
            if n > 6 {
                assert_eq!(added[5], b"gov_view_modifier_entry");
                assert_eq!(added[6], b"gov_view_trade_goods_modifier_entry");
            }
        }
    }
}
