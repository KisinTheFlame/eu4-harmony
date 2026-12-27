use super::*;

// Local presses never arm the native receivers. Each route consumes its
// own stamp once, even when release lands in a different GUI pass.
pub(super) enum PanelTarget {
    Toggle(PressStamp),
    Builder(builders::RightPress),
    Building(PressStamp),
    Missionary(PressStamp),
    Province(provinces::RightPress),
    Unit(units::RightPress),
    Mechanic(mechanics::RightPress),
    Trade(foreign::trade::RightPress),
    Rival(foreign::diplomacy::rivals::RightPress),
    Peace(dialogs::peace::RightPress),
    WarStrip(dialogs::war::strip::RightPress),
    Row(outliner::Held),
    Banner(PressStamp),
}

pub struct PanelPress {
    button: DisplayedObjectId,
    right: bool,
    pub(super) target: PanelTarget,
}

impl PanelPress {
    // CGuiToggle normally emits on mouse down. A published toggle must not
    // notify native receivers or follow a changed row between pointer edges.
    pub fn capture_toggle(button: DisplayedObjectId) -> Option<Self> {
        if button.is_null() || !on_gui_thread() || !uses_ordered_inputs() {
            return None;
        }
        if building_choice(button) {
            return Self::capture(button, false);
        }
        let binding = actions::published(button)?.lifetime();
        Some(Self { button, right: false, target: PanelTarget::Toggle(panel_bus().capture_press(binding)?) })
    }

    pub fn missionary_row(owner: DisplayedObjectId) -> Option<DisplayedObjectId> {
        internal::missionary_hit(owner)
    }

    pub fn capture(button: DisplayedObjectId, right: bool) -> Option<Self> {
        if button.is_null() || !on_gui_thread() || !uses_ordered_inputs() {
            return None;
        }
        let target = if !right && Self::missionary_row(button) == Some(button) {
            let binding = actions::published(button)?.lifetime();
            PanelTarget::Missionary(panel_bus().capture_press(binding)?)
        } else if !right && building_choice(button) {
            let binding = actions::published(button)?.lifetime();
            PanelTarget::Building(panel_bus().capture_press(binding)?)
        } else if let Some(held) = dialogs::peace::right_press(button, right) {
            PanelTarget::Peace(held)
        } else if let Some(held) = dialogs::war::strip::right_press(button, right) {
            PanelTarget::WarStrip(held)
        } else if let Some(held) = provinces::right_press(button, right) {
            PanelTarget::Province(held)
        } else if let Some(held) = units::right_press(button, right) {
            PanelTarget::Unit(held)
        } else if let Some(held) = mechanics::right_press(button, right) {
            PanelTarget::Mechanic(held)
        } else if let Some(held) = foreign::trade::right_press(button, right) {
            PanelTarget::Trade(held)
        } else if let Some(held) = builders::right_press(button, right) {
            PanelTarget::Builder(held)
        } else if let Some(held) = foreign::diplomacy::rivals::right_press(button, right) {
            PanelTarget::Rival(held)
        } else if let Some(row) = outliner::capture(button.addr(), right) {
            PanelTarget::Row(row)
        } else {
            PanelTarget::Banner(host().capture_alert(button.addr())?)
        };
        Some(Self { button, right, target })
    }

    pub fn matches(&self, button: DisplayedObjectId, right: bool) -> bool {
        self.button == button && self.right == right
    }

    pub fn release(self, m: &Memory, idler: IdlerId) -> Result<()> {
        if !on_gui_thread() || !uses_ordered_inputs() {
            return Ok(());
        }
        match self.target {
            PanelTarget::Toggle(stamp) => {
                if let Some(current) = actions::published(self.button) {
                    Action::from(current).apply(m, idler.addr(), Some(stamp))?;
                }
            }
            PanelTarget::Builder(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Missionary(stamp) => {
                if Self::missionary_row(self.button) == Some(self.button) {
                    if let Some(current) = actions::published(self.button) {
                        Action::from(current).apply(m, idler.addr(), Some(stamp))?;
                    }
                }
            }
            PanelTarget::Building(stamp) => {
                if building_choice(self.button) {
                    if let Some(current) = actions::published(self.button) {
                        Action::from(current).apply(m, idler.addr(), Some(stamp))?;
                    }
                }
            }
            PanelTarget::WarStrip(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Peace(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Province(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Unit(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Mechanic(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Trade(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Rival(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Row(held) => outliner::release_held(m, self.button.addr(), self.right, held),
            PanelTarget::Banner(stamp) => host().release_alert(m, idler.addr(), self.button.addr(), self.right, stamp)?,
        }
        Ok(())
    }
}
