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
            0x1452e8d,
            "48 8b 4e 38 48 83 c1 30 48 8b 01 48 8d 54 24 50 ff 90 d8 00 00 00 48 8b 46 38 48 8b 98 78 01 00 00",
            "Position naval missions window from single unit panel",
        )
        .uses(&[GuiWindow::GUI, WINDOW_POSITION, LAYOUT]),
        Point::keep(
            0x1466156,
            "48 8b 4f 40 48 83 c1 30 48 8b 01 48 8d 54 24 50 ff 90 d8 00 00 00",
            "Position unit template list window from single unit panel",
        )
        .uses(&[GuiWindow::GUI, WINDOW_POSITION]),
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

pub(super) fn window_position(w: &WidgetPass, window: usize) -> Result<GuiPos> {
    let gui = window + GuiWindow::GUI;
    let mut pos = [0i32; 2];
    w.call(gui, WINDOW_POSITION, &[gui, pos.as_mut_ptr() as usize])?;
    Ok(GuiPos::from_raw(pos))
}

pub(super) fn offset(m: &Memory, origin: GuiPos, anchor: usize) -> Result<GuiPos> {
    if anchor == 0 {
        return Ok(origin);
    }
    let [x, y] = origin.xy();
    Ok(GuiPos::new(x.saturating_add(m.i32(anchor + positions::VALUE)?), y.saturating_add(m.i32(anchor + positions::VALUE + 4)?)))
}

pub(super) fn dialog_position(w: &WidgetPass, window: usize, key: &[u8]) -> Result<GuiPos> {
    let origin = window_position(w, window)?;
    let layout = w.m.ptr(window + LAYOUT)?;
    if layout == 0 {
        return Ok(origin);
    }
    let anchor = game_string::with_string(w.m, key, |name| FIND_POSITION.target().call(w.m, [layout, name]))?;
    w.check()?;
    offset(w.m, origin, anchor)
}

impl View<'_, '_> {
    pub(super) fn fleet_choice(&mut self, selection: &Selection, choice: &Choice) -> Result<()> {
        let mode = match choice.action {
            Action::Pick(mode) => mode,
            Action::Target(Mission::Fleet, _) => Mission::Fleet,
            _ => return Ok(()),
        };

        let frame = mode.fleet_type().filter(|&n| n != 0).unwrap_or(10);
        self.image(IconNode::new(c"icon", TipSpec::Empty).frame(Some(frame as i32)))?;
        let intent = match (selection.cards.as_slice(), choice.enabled) {
            ([fleet], true) => Some(Intent::PickFleet(self.actor(), *fleet, mode, choice.command.clone())),
            _ => None,
        };
        self.button(ButtonNode::new(c"select_button", click(intent.is_some(), intent), help(choice))).map(drop)
    }

    pub(super) fn regions(&mut self, pickers: &mut BTreeMap<Mission, usize>, dialog: &MissionDialog) -> Result<()> {
        let w = self.widgets();
        let position = dialog_position(w, self.window().addr(), b"exploration_dialog_position")?;
        let Some(popup) = GuiWindow::from_addr(open_picker(w, pickers, Mission::Explore, 0)?) else { return Ok(()) };
        w.set(popup.addr(), GuiWindow::SET_POSITION, &[popup.addr(), packed(position)])?;
        let mut v = self.at_window(popup);
        v.text(c"Title", &dialog.title)?;
        let mut status = ButtonNode::new(c"may_explore_status", Click::Inactive, dialog.may_explore.map(|_| &dialog.status_tip))
            .show(Scripted(dialog.may_explore.is_some()));
        status.frame = dialog.may_explore.map(|can| 1 + i32::from(can));
        v.paint_button(status, |w, b| {
            for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
                w.set(b.0, slot, &[b.0, 0])?;
            }
            Ok(())
        })?;
        let ids = dialog.rows.iter().map(|r| menu_key((r.kind, r.index)) as usize);
        v.list(b"list", b"exploration_entry", ids, |row, i| {
            let target = &dialog.rows[i];
            let frame = target.kind.exploration_type();
            row.image(IconNode::new(c"exploration_type", frame.map(|_| &target.tip)).show(RowScripted(frame.is_some())).frame(frame))?;
            let mut label = LabelNode::new(c"location", Some(target.location.as_bytes()), &target.tip).row();
            if let Some(l) = w.row_label(row.window().addr(), c"location")? {
                label.position = w.original_position(l)?.map(|pos| location_position(pos, frame.is_some()));
            }
            row.field(label)?;
            let intent = target.command.clone().map(|cmd| Intent::SendFleet(row.actor(), cmd));
            row.button(ButtonNode::new(c"send", click(intent.is_some(), intent), &target.tip))?;
            Ok(())
        })?;
        w.refresh_scripted_host(popup.addr(), v.actor(), v.actor())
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
            assert!(missions::node_list(mode).is_none());
            selection.apply(&Local::Menu(Some(Mission::Fleet)));
            assert!(!selection.mission.is_some_and(Mission::selects_region));
        }
        selection.apply(&Local::Menu(Some(Mission::Explore)));
        selection.apply(&Local::Units(UnitSelection::Remove(fleet)));
        assert!(selection.mission.is_none());
    }
}
