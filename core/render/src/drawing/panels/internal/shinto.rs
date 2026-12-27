use super::*;
use eu4_harmony_core_world::domain::internal::shinto::{Incident, Shinto};

impl Pass<'_> {
    pub(super) fn shinto(&mut self, root: usize, shinto: Option<&Shinto>, picker_open: bool) -> Result<()> {
        let visible = shinto.filter(|_| !picker_open);
        let window = self.window(root, b"shinto_specific_window", visible.is_some())?;
        let Some(data) = visible.filter(|_| window != 0) else { return Ok(()) };

        // The background and the four static labels keep the effective .gui
        // definition's sprites and localisation when the window opens.
        let level = &data.isolationism;
        self.label_tip(window, c"isolationism_label", &level.mechanic)?;
        self.label(window, c"isolationism_value", &level.value)?;
        self.label_tip(window, c"isolationism_value", &level.current)?;
        if let Some(icon) = self.widgets.icon(window, c"isolationism_icon")? {
            self.widgets.frame(FrameTarget::Icon(icon), level.frame)?;
            self.tips.tip(icon.0, &level.current);
        }

        for (name, incidents) in [(c"possible_incidents_box", &data.possible), (c"active_incidents_box", &data.active), (c"past_incidents_box", &data.past)] {
            self.incidents(window, name, incidents)?;
        }
        Ok(())
    }

    fn incidents(&mut self, window: usize, name: &CStr, incidents: &[Incident]) -> Result<()> {
        // These rows have no actions. Reuse slots across changes of the
        // same length and replace both the image and tooltip each pass.
        let slots = (0..incidents.len() as u64).collect();
        let rows = self.group(window, name, slots, |_| b"religionview_incident_entry")?;
        for (row, incident) in rows.into_iter().zip(incidents) {
            if let Some(icon) = self.widgets.icon(row, c"incident_icon")? {
                self.widgets.frame(FrameTarget::Icon(icon), incident.frame)?;
                self.tips.tip(icon.0, &incident.tip);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::{world_executor, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::GuiElement,
        test_image::{Image, Object},
    };

    #[test]
    fn a_reused_incident_row_gets_the_new_frame_and_both_tooltip_parts_without_a_click() {
        extern "C" fn find(parent: usize, _: usize) -> usize {
            parent + 8
        }
        extern "C" fn show(_: usize) -> usize {
            0
        }
        extern "C" fn frame(icon: usize, frame: usize) -> usize {
            unsafe { *((icon + 8) as *mut usize) = frame };
            0
        }
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        image.u64(classes::OVERLAPPING_BOX + GuiElement::SHOW, show as *const () as u64);
        let window = Object::new(0x100)
            .points_to(0, Object::new(0x100).u64(GuiWindow::FIND_OVERLAPPING_BOX, find as *const () as u64))
            .u64(8, m.at(classes::OVERLAPPING_BOX) as u64)
            .u8(8 + GuiElement::VISIBLE, 1);
        let row = Object::new(24)
            .points_to(0, Object::new(0x100).u64(GuiWindow::FIND_ICON, find as *const () as u64))
            .points_to(8, Object::new(0x100).u64(GuiElement::FRAME, frame as *const () as u64));
        let viewer = Tag(0x0100_0001_0041_5246);
        let context = world_executor().install_world(true, SessionId::FIRST, Viewer::Player(viewer)).unwrap().root();
        let mut state = State::new(*m, context, HostWindowId::from_addr(window.at()));
        state.groups.insert(window.at() + 8, Group { ids: vec![0], roots: vec![row.at()] });
        for frame in [9, 2] {
            let mut pass =
                Pass { widgets: WidgetPass::new(m, &|| true), idler: 0, viewer, state: &mut state, bindings: BTreeMap::new(), tips: BTreeMap::new() };
            let tip = Tip::new(GameText::from_bytes([frame]).unwrap(), GameText::from_bytes([frame + 1]).unwrap());
            let incident = Incident { frame: i32::from(frame), tip: tip.clone() };
            pass.incidents(window.at(), c"possible_incidents_box", &[incident]).unwrap();
            let hover = &pass.tips[&DisplayedObjectId::from_addr(row.at() + 8)];
            assert_eq!(hover.main, tip.main);
            assert_eq!(hover.delayed, tip.delayed);
            assert_eq!(m.u64(row.at() + 16).unwrap(), u64::from(frame));
            assert!(pass.bindings.is_empty());
        }
    }
}
