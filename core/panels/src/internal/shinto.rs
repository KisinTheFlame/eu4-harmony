use super::*;
use eu4_harmony_core_domain::internal::shinto::{Incident, Shinto};

impl View<'_, '_> {
    pub(super) fn shinto(&mut self, shinto: Option<&Shinto>, picker_open: bool) -> Result<()> {
        let visible = shinto.filter(|_| !picker_open);
        let Some((mut window, data)) = self.subwindow(b"shinto_specific_window", Some(visible.is_some()))?.zip(visible) else { return Ok(()) };
        let level = &data.isolationism;
        window.text_tip(c"isolationism_label", &level.mechanic)?;
        window.label_tip(c"isolationism_value", &level.value, &level.current)?;
        window.framed(c"isolationism_icon", level.frame, &level.current)?;
        for (name, incidents) in [(c"possible_incidents_box", &data.possible), (c"active_incidents_box", &data.active), (c"past_incidents_box", &data.past)] {
            // Passive incidents reuse each position and refresh the image and tip.
            window.group(name, (0..incidents.len()).map(|i| RowSpec::new(i, b"religionview_incident_entry")), |row, i| row.incident(&incidents[i]))?;
        }
        Ok(())
    }
    fn incident(&mut self, item: &Incident) -> Result<()> {
        self.framed(c"incident_icon", item.frame, &item.tip)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::publication::{panel_bus, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::GuiElement,
        test_image::{Image, Object},
    };

    #[test]
    fn a_reused_incident_row_gets_the_new_frame_and_both_tooltip_parts_without_a_click() {
        extern "C" fn find(parent: usize, _: usize) -> usize {
            parent + 8
        }
        extern "C" fn frame(icon: usize, frame: usize) -> usize {
            unsafe { *((icon + 8) as *mut usize) = frame };
            0
        }
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 1);
        let row = Object::new(24)
            .points_to(0, Object::new(0x100).u64(GuiWindow::FIND_ICON, find as *const () as u64))
            .points_to(8, Object::new(0x100).u64(GuiElement::FRAME, frame as *const () as u64));
        let viewer = Tag(0x0100_0001_0041_5246);
        let context = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(viewer)).unwrap().root();
        let mut state = State::new(*m, context, HostWindowId::from_addr(row.at()));
        let w = WidgetPass::new(m, &|| true);
        for frame in [9, 2] {
            let tip = Tip::new(GameText::from_bytes([frame]).unwrap(), GameText::from_bytes([frame + 1]).unwrap());
            let incident = Incident { frame: i32::from(frame), tip: tip.clone() };
            state.canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap().incident(&incident).unwrap();
            let hover = &state.canvas.pending_tips()[&DisplayedObjectId::from_addr(row.at() + 8)];
            assert_eq!(hover.main, tip.main);
            assert_eq!(hover.delayed, tip.delayed);
            assert_eq!(m.u64(row.at() + 16).unwrap(), u64::from(frame));
            assert!(state.canvas.pending_actions().is_empty());
        }
    }
}
