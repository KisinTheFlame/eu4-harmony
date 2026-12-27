//! The mission menu owns one detached window shared by all four region pickers.
use super::*;
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_domain::units::MissionDialog;
use eu4_harmony_core_native::objects::gui::positions;
use panels::widgets::ORIGINAL_POSITION;

const WINDOW_POSITION: usize = 0xd8;
const LAYOUT: usize = 0x178;
static FIND_POSITION: CheckedCall<2> = CheckedCall::direct(0x1416ece, "e8 4d 73 14 00", "Find a local position in a naval mission window");

pub(super) fn points() -> Vec<Point> {
    vec![
        FIND_POSITION.point(),
        Point::keep(
            0x1416e5a,
            "48 83 c1 30 48 8b 01 48 8d 55 30 ff 90 d8 00 00 00 48 8b 86 98 02 00 00 48 8b 98 78 01 00 00",
            "Mission window screen position and layout",
        )
        .uses(&[GuiWindow::GUI, WINDOW_POSITION, LAYOUT]),
        Point::method(classes::WINDOW_GUI, WINDOW_POSITION, 0x10a1030, "Read the mission window position"),
        Point::keep(
            0x10a1030,
            "40 53 48 83 ec 20 48 8b 41 d0 48 83 c1 d0 48 8b da 48 8d 54 24 30 ff 90 68 01 00 00",
            "Read screen coordinates through the window GUI",
        ),
        Point::keep(0x1416f16, "8b 8b e4 00 00 00 8b 83 e0 00 00 00 01 45 30 01 4d 34", "Exploration dialog offset")
            .uses(&[positions::VALUE, positions::VALUE + 4]),
        Point::keep(0x10c123c, "ff 50 30", "Position the exploration window").uses(&[GuiWindow::SET_POSITION]),
        Point::keep(0x10c06ee, "ff 92 f8 02 00 00", "Hide the exploration icon on region rows").uses(&[scripted::CTRL_SCRIPT_HIDE_SLOT]),
        Point::keep(0xefda5b, "8b 91 2c 02 00 00 8b 81 28 02 00 00", "Original label position from the active layout")
            .uses(&[ORIGINAL_POSITION + 4, ORIGINAL_POSITION]),
    ]
}

fn location_position(original: GuiPos, exploration: bool) -> GuiPos {
    let [x, y] = original.xy();
    GuiPos::new(if exploration { x } else { x.saturating_sub(20) }, y)
}

fn dialog_position(w: &WidgetPass, nodes: usize) -> Result<GuiPos> {
    let gui = nodes + GuiWindow::GUI;
    let mut pos = [0i32; 2];
    w.call(gui, WINDOW_POSITION, &[gui, pos.as_mut_ptr() as usize])?;
    let layout = w.m.ptr(nodes + LAYOUT)?;
    if layout != 0 {
        let anchor = game_string::with_string(w.m, b"exploration_dialog_position", |name| FIND_POSITION.target().call(w.m, [layout, name]))?;
        w.check()?;
        if anchor != 0 {
            pos[0] = pos[0].saturating_add(w.m.i32(anchor + positions::VALUE)?);
            pos[1] = pos[1].saturating_add(w.m.i32(anchor + positions::VALUE + 4)?);
        }
    }
    Ok(GuiPos::from_raw(pos))
}

impl Paint<'_> {
    pub(super) fn fleet_choice(&mut self, row: usize, choice: &Choice) -> Result<()> {
        let mode = match choice.action {
            Action::Pick(mode) => mode,
            Action::Target(Mission::Fleet, _) => Mission::Fleet,
            _ => return Ok(()),
        };
        if let Some(icon) = self.w.icon(row, c"icon")? {
            let frame = mode.fleet_type().filter(|&n| n != 0).unwrap_or(10);
            self.w.frame(FrameTarget::Icon(icon), frame as i32)?;
        }
        let Some(button) = self.w.button(row, c"select_button")? else { return Ok(()) };
        self.w.enabled(button, self.selection.cards.len() == 1 && choice.enabled)?;
        if let ([fleet], true) = (self.selection.cards.as_slice(), choice.enabled) {
            let intent = Intent::PickFleet(self.actor, *fleet, mode, choice.command.clone());
            self.wanted.insert(DisplayedObjectId::from_addr(button.0), intent);
        }
        Ok(())
    }

    pub(super) fn regions(&mut self, pickers: &mut BTreeMap<Mission, usize>, host: &mut Host, nodes: usize, dialog: &MissionDialog) -> Result<()> {
        if nodes == 0 {
            return Ok(());
        }
        let [x, y] = dialog_position(self.w, nodes)?.xy();
        let popup = open_picker(self.w, pickers, Mission::Explore)?;
        if popup == 0 {
            return Ok(());
        }
        let pos = x as u32 as usize | ((y as u32 as usize) << 32);
        self.w.set(popup, GuiWindow::SET_POSITION, &[popup, pos])?;
        self.label(popup, c"Title", &dialog.title)?;
        if let Some(status) = self.w.button(popup, c"may_explore_status")? {
            for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
                self.w.set(status.0, slot, &[status.0, 0])?;
            }
            self.w.scripted(status.0, dialog.may_explore.is_some())?;
            if let Some(can) = dialog.may_explore {
                self.w.button_frame(status, 1 + i32::from(can))?;
                self.tips.tip(status.0, &dialog.status_tip);
            }
        }
        let ids = dialog.rows.iter().map(|r| menu_key((r.kind, r.index)));
        let rows = self.list(host, popup, b"list", b"exploration_entry", ids)?;
        for (row, target) in rows.into_iter().zip(&dialog.rows) {
            let frame = target.kind.exploration_type();
            if let Some(icon) = self.w.icon(row, c"exploration_type")? {
                self.w.row_scripted(row, icon.0, frame.is_some())?;
                if let Some(frame) = frame {
                    self.w.frame(FrameTarget::Icon(icon), frame)?;
                    self.tips.tip(icon.0, &target.tip);
                }
            }
            if let Some(label) = self.w.row_label(row, c"location")? {
                self.w.text(label, target.location.as_bytes())?;
                self.tips.tip(label.0, &target.tip);
                if let Some(original) = self.w.original_position(label)? {
                    panels::internal::move_label(self.w, label, location_position(original, frame.is_some()))?;
                }
            }
            if let Some(button) = self.w.button(row, c"send")? {
                self.w.enabled(button, target.command.is_some())?;
                self.tips.tip(button.0, &target.tip);
                if let Some(command) = &target.command {
                    self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::SendFleet(self.actor, command.clone()));
                }
            }
        }
        self.w.refresh_scripted_host(popup, self.actor, self.actor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_missions_restores_the_layout_and_keeps_row_identities_distinct() {
        let original = GuiPos::new(13, -8);
        assert_eq!(location_position(original, false), GuiPos::new(-7, -8));
        assert_eq!(location_position(original, true), original);
        assert_ne!(menu_key((Mission::Explore, 7)), menu_key((Mission::Coast, 7)));
        assert_ne!(menu_key((Mission::Hunt, 7)), menu_key((Mission::Intercept, 7)));
        let fleet = MapUnitId { kind: MapUnitKind::Navy, id: 88 };
        let mut selection = Selection { cards: vec![fleet], ..Default::default() };
        for mode in [Mission::Explore, Mission::Hunt, Mission::Blockade, Mission::Intercept] {
            selection.apply(&Local::Menu(Some(mode)));
            assert!(selection.mission.is_some_and(Mission::selects_region));
            assert!(node_list(mode).is_none());
            selection.apply(&Local::Menu(Some(Mission::Fleet)));
            assert!(!selection.mission.is_some_and(Mission::selects_region));
        }
        selection.apply(&Local::Menu(Some(Mission::Explore)));
        selection.apply(&Local::Units(UnitSelection::Remove(fleet)));
        assert!(selection.mission.is_none());
    }
}
