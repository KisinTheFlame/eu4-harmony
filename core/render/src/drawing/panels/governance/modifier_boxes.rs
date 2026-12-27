//! Overlapping boxes own the complete base entries, including their windows.
//! Native government entries retain live modifier pointers, so only use
//! ordinary list entries and publish the tooltip on the row and its image.
use super::*;
use data::GovernmentModifier;
use eu4_harmony_core_native::objects::{gui::overlapping, GuiElement};

const PER_BOX: usize = 7;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf3714d, "83 fe 07", "Government modifiers per box").uses(&[PER_BOX]),
        Point::keep(0xf36a9e, "ff 90 78 02 00 00", "Clear a government modifier box").uses(&[overlapping::CLEAR]),
        Point::keep(0xf37142, "ff 90 60 02 00 00", "Add a government modifier entry").uses(&[overlapping::ADD]),
    ]
}

fn template(item: &GovernmentModifier) -> &'static [u8] {
    match item {
        GovernmentModifier::Modifier { .. } => b"gov_view_modifier_entry",
        GovernmentModifier::Trade { .. } => b"gov_view_trade_goods_modifier_entry",
    }
}

fn layout(w: &WidgetPass, root: usize, items: &[GovernmentModifier], mut add: impl FnMut(usize, &GovernmentModifier) -> Result<()>) -> Result<()> {
    let mut groups = items.chunks(PER_BOX);
    // The effective layout determines the number of boxes. Continue
    // through empty boxes to remove entries left by the previous viewer.
    for index in 1..=4096 {
        let name = pages::field(&format!("modifiers_box_{index}"))?;
        let at = w.overlapping_box(root, &name)?;
        if at == 0 {
            break;
        }
        w.set(at, overlapping::CLEAR, &[at])?;
        let Some(group) = groups.next() else { continue };
        for item in group {
            add(at, item)?;
        }
        w.set(at, overlapping::FORMAT, &[at])?;
        // SHOW opens the windows just attached. Layout owns clipped boxes.
        if w.m.u8(at + GuiElement::VISIBLE)? != 0 {
            w.visible(at, true)?;
        }
    }
    Ok(())
}

impl View<'_> {
    pub(super) fn modifier_boxes(&mut self, root: usize, items: &[GovernmentModifier]) -> Result<()> {
        layout(&self.widgets, root, items, |at, item| {
            let row = lists::create(&self.widgets, self.manager.addr(), template(item))?;
            self.widgets.set(at, overlapping::ADD, &[at, row.entry.addr(), 1])?;
            let window = row.root.addr();
            let tip = match item {
                GovernmentModifier::Modifier { tip, .. } | GovernmentModifier::Trade { tip, .. } => tip,
            };
            self.tips.tip(window, tip);
            if let Some(icon) = self.widgets.icon(window, c"icon")? {
                match item {
                    GovernmentModifier::Modifier { texture, .. } => panels::development::icons::texture(&self.widgets, icon.0, texture.as_bytes())?,
                    GovernmentModifier::Trade { frame, .. } => self.widgets.frame(FrameTarget::Icon(icon), *frame)?,
                }
                self.tips.tip(icon.0, tip);
            }
            if let Some(bg) = self.widgets.icon(window, c"modifier_bg")? {
                self.tips.tip(bg.0, tip);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::gui::classes,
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
            layout(&w, root.at(), &items[..n], |at, item| {
                added.push(template(item));
                m.write(at + 8, &[m.u8(at + 8)? + 1])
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
